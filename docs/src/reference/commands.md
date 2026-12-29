# Command Surface

Every command prikk accepts, in one place. This page is an inventory, not a tutorial — each command's
own behaviour, refusals, and worked examples live in the [guide](../guide/tutorial.md), and the
[Git→prikk mapping](git-mapping.md) explains where the vocabulary differs from Git's.

Every command accepts `--help` for its own usage, and `prikk help <command>` is the same thing (one code path: the same
text and exit code):

```text
prikk <command> --help
prikk help <command>
```

`prikk`, `prikk --help`, `prikk -h` and `prikk help` print the top-level help: the commands in groups (start; record your work;
read history and files; branches and tags; share with others; trust; merge; undo sealed work; check and repair), one line each,
in 80 columns. Each command's full synopses are in its own help. `prikk help <unknown>` is the unknown-command error (exit
2). The groups and each one-line summary are fields of the same command table dispatch uses, so the help cannot list a command
that does not exist or miss one that does; this page's list below stays a flat inventory of invocations.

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

**A command that writes waits a few seconds for a lock whose holder is running.** When it finds a lock held by a process that
appears to be running, or a ref publication in flight, it waits for it, up to 5 seconds, and says on stderr after the first second what it
waits for; a holder that does not appear to be running, or cannot be judged, is refused at once. `PRIKK_LOCK_WAIT_SECONDS`
sets the bound in whole seconds (`0` refuses at once; 300 is the longest; **a value that is not a whole number from 0 to 300 never makes prikk
wait**: the refusal comes at once and ends `(not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "<value>")`). `verify`, `status`, `worktree-status`, `doctor`, `unlock` and `compact` never wait. A refusal after a wait ends `(waited 5 s: pid N still appears to be
running)`; exit codes, finding ids and stdout are unchanged. See [concurrency and locking](./concurrency-locking.md#waiting-for-a-holder-that-is-running).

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
- **The content stays.** The patch stays in the recovery log and the blobs it wrote stay in the object store (`prikk verify` lists what nothing else reaches as unreached); **no command removes them.** `prikk archive export` leaves them out of a copy (an archive imported into a new repository is the way to a store without them: [backup and restore](../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit); for an object over 256 MiB, which `archive export` refuses, the way is `bundle export --ref <branch>` and then `bundle import --adopt` in a new repository). If a commit held a password, change the password.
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

**Authoring and delivery (RFC 172 §2).**
- **`setup` reusing a maintainer key says so** (`reusing the maintainer key <id> from <dir>`) and does not refuse.
- **A machine that holds an author key and no maintainer key**, when it meets a command that signs a publication, is told the first step: `prikk key generate --role maintainer --out <path>`, then the `prikk trust maintainer add` line it prints, then `PRIKK_MAINTAINER_SEED_FILE`. The sentence is the same for an author-only machine and for a maintainer who deleted both maintainer files, and it is not shown when no author key is usable or when a named `PRIKK_MAINTAINER_SEED_FILE` is the one missing.
- **The "not trusted by policy" refusal lists the adopted ids** (`adopted here: …`), and `key status` prints `adopted here: …` after `binding: not-adopted`.
- **`key generate --out <path> --role author|maintainer`** prints the next steps of that role (`--role` needs `--out`, and `--out` refuses on Windows, *`--out` does not write a seed to a file on Windows*, so `--role` does too; the ROADMAP row "`key generate --role` on Windows" is a candidate, unscheduled); with no `--role` it prints the maintainer's steps and a `note:` that the same seed works as an author key.
- **The new-key route, per platform (0.68.0).** Every message that tells a person to make a new key (the trust refusals, `retire`'s last-key refusal, `doctor`'s recommendation, the missing-seed refusal, `setup`'s) names one route, and it is the one that works where it is printed. **Unix:** `prikk key generate --out <path> --role maintainer` (or `author`), which writes the seed and its key-id file. **Windows**, where `--out` refuses: `prikk key generate`, which prints the seed, the key id and the public key; its next steps do not recommend `--out` or name a file mode, and say to save the seed and its key-id file in the key directory (`%APPDATA%\prikk`, per-user by the platform's access rules), or elsewhere with `PRIKK_MAINTAINER_SEED_FILE` (`PRIKK_AUTHOR_SEED_FILE`) pointed at the seed, and, for a second maintainer key beside the one in the key directory, to save it elsewhere so the current seed is not overwritten. The command after it is the same on both platforms, with the id and the public key it printed. The missing-seed refusal names the two places on Windows: ``Create one with `prikk key generate` (save the seed it prints as <seed>, and its key id as <seed>.key-id)``.
- **The author key per patch:** `show` prints `author <key id> (<outcome>), key <64 hex digits>` under each patch (where no key is recorded for the id, the line says so in place of the key; **the text of `sync pending` has no author**: its header, then one patch id per line), and `show --format json`, `status --format json` (each queued patch) and `sync pending --format json` carry `author` (`{outcome, key_id, public_key}`, `null` for a patch with no AUTHOR signature; `public_key` is `null` where no key is recorded). **It is the id the signature names, not a verified author**: `sound` means the signature verifies against the key material recorded for the id, and for a patch that arrived in a delivery that material came with it.
- **`ref complete <ref> --plan-only` needs no seed:** it prints the configured key id (from the `.key-id` file beside the seed, or `PRIKK_MAINTAINER_KEY_ID`) and what the real run needs, never opens the seed, and **exits `0` where it exited `1` for a missing seed**; the real run still proves the seed.

**`unlock --format json`: `unlock-listing-v1`, the listing only.** The fields, the closed sets and the rule for `path` are in [JSON output](json.md#unlock-listing-v1). **Liveness is advisory, as the text says:** `does-not-appear-running` and `unknown` are not proof it is safe to clear a lock. `--lock`, `--yes` and `--force` with `--format json` are a usage error (exit `2`).

**`doctor --format json`: `doctor-report-v1`, plain `doctor` only.** The fields (`verify`, a whole `verify-report-v1`; `issues[]` with the typed `repair`; `summary`), the closed sets and the repairs a machine may run are in [JSON output](json.md#doctor-report-v1). The output of `doctor --repair-…` and of a recovery mode stays text, and `--format json` with one is a usage error (exit `2`, nothing on stdout). The exit code is the text's.

**`doctor --repair-tails [--plan-only]` truncates the incomplete final bytes of every file listed here**, saving them first, and refuses interior damage in any of them, the same way with or without `--plan-only`. The list is what `prikk doctor --repair-tails --plan-only` prints, one line for each file, in this order, named as the program names them: `WAL`, `pointer index`, `trust keys`, `trust policy`, `author keys`, `received index`, `pointer index generation log`, `received index generation log`, `trust policy generation log`, `ref log`, `trust chain`, `trust witness`, `trust anchor`, `unaccepted log` (a line reads `nothing to repair` where the file has no incomplete final bytes).

**`doctor --remove-ref-candidates` removes the files left in `.prikk/refs/tmp`, saving each in the recovery log first.** They are ref pointer
candidates from the publication path RFC 102 Stage 4 retired; no version writes one and no code reads one. It refuses at a running publisher of a
ref a candidate names (it never waits), and at a non-file in the directory. `--plan-only` prints each file, what it is and its size, and writes
nothing; a repeat prints `no ref pointer candidate remains`. It also removes an empty directory in `refs/tmp` (nothing is saved for it); a directory
that holds something, a symbolic link or anything else makes it refuse, naming the entry: prikk never wrote it, so no prikk command removes it. It runs alone. `prikk doctor --recovery-restore <run>` recreates a removed file where
nothing is.

**`doctor --remove-stale-temps` removes the temporary files an atomic replace left behind.** `commit`, `seal`, **`verify`** (it writes the replay-verified record with no writer lock), `init`, `format upgrade` and `doctor --rebuild-caches` write a file whole beside its destination (`<file>.tmp.<pid>.<writer token>.<random>`, in `.prikk/`, `.prikk/cache/` and `.prikk/containers/`) and rename it over the destination; a command killed in between leaves the copy. **The destination holds the real bytes, so removing a temporary loses nothing and the verb saves nothing** (it writes no recovery-log entry). **The rule:** a temporary is removed only when its **name proves it was made on this machine** (the token is a hash of the machine identity and pid namespace the lock judge reads, never the identity itself) **and the pid in it is not running**; the judgement is made again, under the lock, just before each removal, and **a pid that is running, a reused one included, keeps the file.** `verify` prints one `warning:` line per such file (nothing at zero) and `temp_files.stale` in JSON; `--plan-only` lists what would be removed. **A temporary whose writer cannot be judged** (a name with no writer token, as an older prikk wrote it ([what older releases left](release-compatibility.md#what-older-releases-left)), another machine's, another pid namespace's) is listed as such (`temp_files.unjudgeable`, with its reason) and removed only with **`--force`**, which is a person's decision, as for `unlock`. **The worktree's own leftovers (0.71.0).** A worktree write that is stopped (`bundle import --adopt`, `archive import --adopt`, `branch switch`, a checkout) leaves `<file>.tmp.<pid>.<writer token>.<random>` beside the file it was to replace; 0.63.0 through 0.70.0 named it without the token (`<file>.tmp.<pid>.<random>`), so a leftover of those releases cannot be judged. The verb lists the ones beside **a file the current branch tracks or the recorded baseline names** (a name the repository itself tracks is a file, not a leftover; one beside a file nothing tracks is not listed: **a stopped `branch switch` whose target branch adds a file that neither the current branch nor the baseline names leaves its temporary beside a file nothing tracks yet, which the verb does not list; `worktree-status` and `commit` still name and refuse it, and you delete it**), by the file's path in the worktree, and **removes one only when its name proves it was made on this machine by a pid that is not running**. **A worktree temporary whose writer cannot be judged is listed (`kept`, with the reason) and never removed, `--force` included:** the worktree's files are yours, so you delete it. Nothing is saved when one is removed: it is a copy of bytes the repository holds. `worktree-status` names an untracked file of that shape (its line says the file is a temporary a stopped write left, and which file it was writing) with the `[refused: …]` that `commit` raises for it. `--remove-stale-temps` without `--force` is on the machine-repair list (`is_machine_repair`); with `--force` it is not. It refuses at a running holder of the active lock (it never waits) and runs alone (only `--plan-only` and `--force` go with it). **No prikk command deletes key material:** a `setup` or `key generate` that stopped may leave `<seed>.tmp.<pid>.<nanos>` beside a key, which `key status` lists as the user's to remove (`temporary file: <path> (…)`; `roles[].temporary_files` in JSON). The retired `object temp warnings: N` line of `verify` (a class nothing has written since format 3) and `PRIKK-DOCTOR-OBJECT-TEMP-DEBRIS` are gone; `warning_counts.object_temp_files` stays in `verify-report-v1` at `0`.

**`doctor --rebuild-caches` rebuilds every derived cache that has a divergence check, and removes a damaged
trusted-history cache.** The two it rebuilds are `.prikk/cache/commit-index.v2` and
`.prikk/cache/lifecycle-state.v1`; both only save `commit` work and hold no history, so the verb writes no
recovery-log entry. It names each cache and the count it read:
- **the commit-index** is rebuilt from the worktree: every file `commit` would scan is read once (the
  current branch's baseline decides each file's kind) and a correct index is written. A file written too
  recently to trust (see below), changed while being read, or holding content `commit` refuses is read but
  left out;
- **the lifecycle-state cache** is rebuilt by **a full replay of the current branch's lineage from scratch**
  — never an incremental step, never the old cache — and written with its step count reset. It prints how
  many blocks it replayed and how many nodes it wrote. A branch with no published history has nothing to
  cache; the verb says so and leaves the file alone;
- **the trusted-history cache** (`.prikk/cache/trusted-history.v1`) is removed when `doctor` would
  note it damaged, and the verb says so (`trusted-history cache: damaged; removed: …`; `--plan-only` says
  `would be removed`). The next write judges the history once and keeps it again. It is not rebuilt here: the
  judgement belongs to a write. **Something at that path prikk did not write** (a directory, a symbolic link)
  refuses the verb, plan and run alike, before anything is written, and is never removed. **Nor is an entry prikk could not inspect**
  (its kind, or the file, could not be read: permissions): the verb refuses it in words, *… could not be inspected (…), and prikk does not
  remove what it cannot tell is its own: …; nothing was removed or written*.

Both run under one lock, the active lock `commit` takes: a `commit` running meanwhile fails with `lock
conflict` instead of racing it. `--plan-only` takes no lock, counts what it would read (files; blocks) and
writes nothing. It runs alone (only `--plan-only` goes with it). `verify` and `doctor` name it when they
find either divergence (a commit-index entry `commit` would trust fails both; one it reads again is a warning in both); for the lifecycle cache they say **before your next commit**, because `commit`
trusts that cache for an incremental step (a full replay replaces it only every 64 steps), so a divergent one
can make the next commits wrong. `doctor`'s severity stays a warning, so no repair is blocked.

**`commit` skips reading a file only where its size, modification time, change time and identity are those it recorded.** The change
time (`ctime`; on Windows `ChangeTime`) is set by the file system at every write and metadata change, and the calls that restore a file's
timestamps do not set it; the identity is the volume and the file (device and inode). So a file rewritten with the same length and the same
modification time, as extracting an archive with fixed timestamps again, `cp -p` and `rsync -t` do, is read and its edit committed. A `chmod`, a `touch` or a copy of the whole repository costs one more read of the files concerned and records nothing
they did not change. **Where this still cannot tell:** a file system that keeps no change time of its own (FAT and exFAT may not), and, on
Windows, a program that sets `ChangeTime` itself. The cache is `.prikk/cache/commit-index.v2`; the first `commit` after upgrading reads every
tracked file once and removes the old `commit-index.v1` ([an older prikk on the same repository](release-compatibility.md#two-releases-reading-one-repository) rebuilds its own).

**`commit` does not record an entry for a file written inside the file system's current timestamp tick.**
An entry is left out when the file's mtime or change time is not older than the file system's own clock at the moment
`commit` took its lock (the creation stamp of the lock file, so the comparison holds on a coarse-clock
file system too). The next `commit` reads that file once; nothing else changes. This closes the
cache-validity specification's first residual-risk class (a rewrite in the same tick as the recorded
times).

**What `--from` and `--target` accept.** `branch create --from REF` takes any published ref: a
branch ref names its Block directly, and a tag ref is dereferenced through its tag object, so
`--from tags/v1` publishes the new branch at the Block that tag names. `tag create --target` takes a
block id or a **branch** ref, and **refuses a tag ref** — a tag of a tag is outside the model (ref →
tag object → block, one hop), and resolving it silently would make `--target tags/v1` and `--target`
that tag's own block indistinguishable in history. The refusal names both accepted forms. **A bare block id
is held to the same standing `branch create --from <block id>` demands:** the block must be reached by
a local branch or tag. A block held only through a received ref, or reached by nothing, refuses by name before
anything is written, with the same way forward (`bundle import --adopt` or `archive import --adopt`, then the
same command). A block a local branch or tag reaches is unaffected, and so is `--target <branch ref>`.

**Which tip `tag create --target <ref>` names.** The ref's tip **as the command reads it, before it writes**; the `target block:` line it
prints is that block, and it is what the tag is written at. A publication that completes while the command waits for a container lock to write its
tag (the object store's, or the pointer index's) is **not reflected**: the tag then names a tip the ref really had when the command read it, older than what was published while it waited. This is
the same with the wait off (`PRIKK_LOCK_WAIT_SECONDS=0`). `tag create` takes no active lock for its work, on purpose: beside a long `sync seal` it
interleaves instead of waiting for it (after publishing, it tries once for the lock, only to keep its history judgement, and goes on without it if it is taken: see [Concurrency and locking](concurrency-locking.md)). **`branch create --from <ref>` does take the active lock**, which a running `seal` holds for its whole run, so
it waits for the seal as a whole and names the published tip. To tag the tip a running `seal` is publishing, run `tag create` after that `seal` has returned; `prikk unlock`, with no argument, lists
the locks still held and changes nothing.

**Key ids.**
- `setup` (when it creates a seed) and `key generate --out` write the new key's id,
  `ed25519-<first 16 hex of the public key>`, beside the seed, as `<role>.key-id` in the key directory or
  `<seed path>.key-id`.
- Every signer, `setup` and `key status` resolve the id the same way: `PRIKK_<ROLE>_KEY_ID`, else that
  file, else the legacy role word.
- `setup` adopts the maintainer key under the resolved id and prints it.
- `key status` reports `key_id_source` as `environment`, `key-file` or `default`, and a key-id file that
  does not hold its seed's id as `reason: key-id-file-mismatch`, which refuses signing.

**`format upgrade` is explicit, verified and one-way.** Format 7 is format 6 plus "an object id may hold several records, the last
authoritative", format 8 adds "a repository path may be non-ASCII", format 9 "a trust change is a record in the trust chain" (see
`trust maintainer add`), and format 10 "the chain has an anchor, a second witness outside `trust/`". A repository may
be any of 6 to 12 ([which release made which](release-compatibility.md#repository-format-transitions)). **New repositories are format 10,
unless `prikk init --repository-format 8` or `9` asks for an earlier format.**
`prikk format upgrade` moves a format-6, 7, 8 or 9 repository to 10 in one step. It takes the writer lock, runs the same verification as
`prikk verify` and refuses — changing nothing — unless it would exit 0. **It then derives the trust set first, so a broken chain or witness is refused and no anchor is ever made from one; completes the witness if a killed trust writer left the chain one record ahead (and makes it, empty, where there is none: formats 6, 7 and 8 have none, and a format-9 repository has none until its first trust change); writes the anchor, `.prikk/anchor/trust.container`, whole from the witness's records through a temporary file and a rename, replacing any anchor file already there; and only then overwrites the `.prikk/FORMAT` marker in place and flushes it** (no rename; the marker is one digit and a newline before the upgrade and `10` and a newline after it, so it is one three-byte write at offset 0). A kill before the anchor's rename leaves the repository as it was; after it and before the marker, a format-9 repository that holds an anchor file, and the run again completes it. Nothing else stored is rewritten. **It writes the anchor, the witness where there is none, the marker, and the `verify` it runs first writes the replay-verified record, `.prikk/cache/replay-verified-blocks.v1` (a cache, which `verify` rebuilds and which carries the version); nothing else: no chain record and not even the chain's container** (the first trust change after it creates it). It is idempotent on a format-10
repository, never runs by itself, and has no inverse: an older prikk that does not know format 10 refuses the
repository at open (`unsupported format version: 10`; [which](release-compatibility.md#repository-format-transitions)). **`prikk format upgrade --to 11` (0.69.0) moves a repository of 6, 7, 8, 9 or 10 to format 11, on demand:** a plain `format upgrade` stops at 10, and nothing else moves a repository to 11 but `--to 11` (`init` and `setup` make 10, and keep an 11 they find). **Format 11 is format 10 plus one trust record kind, tag 5, which moves a retired key's point earlier** (`retire --key-id K --at …` of a key that is retired already; see below): a record that is not there changes nothing, so every repository stays readable by the same reader until the first move is written; but the marker says 11, and **a prikk older than 0.69.0 refuses the repository at open with `unsupported format version: 11`** (it is not damaged: upgrade prikk). It is one more three-byte write of the marker and has no inverse. **Over a lost or damaged marker, `--to 11` restores the marker and goes on to 11 in the same run** (the restore is the one above; it prints both); a plain `format upgrade` stops at the restore. **It runs the same verification as the upgrade to 10, except that it does not wait for findings of *what keys signed*** (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`, `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` and `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`, the publication-trust findings): a key retired at a point it signed after leaves `verify` at 1, and the move that contains the theft further needs this upgrade, so it must not be refused for that finding. Its line then says *upgraded from N to 11; `prikk verify` still reports findings of what keys signed: the move you need is now possible*, so an exit `0` does not read as all well. **Every other blocking condition keeps refusing it**, nothing written: the chain's own findings (a record that does not link or verify, a record kind this prikk does not know, an invalid policy), a lost or damaged marker (the restore's verification is the strict one), an anchor that disagrees with the chain, an interrupted ref publication, and any failure in objects, refs, the WAL or a stage. A plain `format upgrade` (to 10) waits for every finding, as before. For non-ASCII paths, `commit` and `worktree-status` suggest it in one situation only: a non-ASCII path in a
format-6 or format-7 repository is refused, naming the path, the format needed and `prikk format upgrade`.
**`prikk init [path] [--repository-format 8|9|10] [--format json]`.** Without the flag `init` makes format 10; **`--repository-format 8` and `9` make the repository an older prikk made and opens** ([which](release-compatibility.md#repository-format-transitions)), **with the one empty file every `init` makes since 0.70.0, `.prikk/import/journal`**: an older prikk opens it and works in it, but its own `setup` over the directory says it already holds a repository. **Only 8, 9 and 10** (every prikk that reads 6 or 7 reads 8): any other value is a usage error (exit 2) naming the three. **Format 10's `init` also writes the witness and the anchor, both empty.** **The flag is `--repository-format`, not `--format`**, which on every command with a JSON form means `--format json` (`init --format json` prints `init-v1`, `{"format": N}`, and makes a refusal a `refusal-v1`). **An existing repository keeps its format**: the same flag is a no-op over an existing repository; **a different one is refused (exit 1, `refusal-v1` `repository-format-mismatch`) before anything is written** (a missing empty container is not even recreated), naming the repository's format and, for a higher number over a lower one, `prikk format upgrade`; for a lower one over a higher, that no command moves a repository to an older format. `setup` makes the default format, 10. A killed `init`'s marker temporary is recognised for either format, and the rerun's flag decides the marker.

**`prikk format upgrade --to 12` moves a repository of any format from 6 to 11 to format 12, on demand** (`init` and `setup` make 10; a plain `format upgrade` stops at 10, and nothing else moves a repository to 12). **Format 12 is format 11 plus two things: the record that retires an AUTHOR key** (`prikk trust author retire`, below), **and the log of work taken back** (`.prikk/unaccepted.container`, made empty before the marker moves; `prikk sync unaccept`, below). A record or a file that is not there changes nothing, but the marker says 12, and **every prikk older than 0.72.0 refuses the repository at open with `unsupported format version: 12`** (it is not damaged: upgrade prikk; there is no way back: the two commands that need format 12 say so when they refuse, the help line says so, and the upgrade says so when it is done). It runs `verify`'s check first, as the other upgrades do. **When it is done it names what it wrote**: the marker, the empty log (`.prikk/unaccepted.container`, **only where this run made it**: the empty file of an upgrade that stopped is not named), the replay-verified cache, and from a format below 10 the chain's anchor and witness (the witness only where there is none); and what format 12 brings, `prikk trust author retire --key-id <id>` and `prikk sync unaccept <patch-id>...`. **Over a lost marker**, `format upgrade` restores 12 where the log of work taken back is there or the chain holds a retirement of an AUTHOR key, and says so; an upgrade that stopped between the log and the marker left a working format-10 (or 11) repository with an empty log in it, which every command and every older prikk reads as before (run, with published 0.71.0), and `format upgrade --to 12` finishes it. A prikk older than 0.72.0 also cannot read **a trust record that holds a retirement**: `prikk trust import <file>` of one says `not a trust-record file: a chain record is not exactly one sound frame` and writes nothing (run, with 0.65.0 to 0.71.0).

**`prikk format show [path] [--format json]`** prints the repository's format and **writes nothing**: it opens the repository as every reader does and reads the marker, with no `verify` and no lock, so it is cheap enough to run before every delivery. Text: `repository format: 8`. JSON: `format-show-v1`, `{"schema_version": "format-show-v1", "format": <the repository's>, "current": <the default format, 10>}`. **`current` is the default format, the one `init` makes (10), and not the newest format this prikk reads (12)**: a `format` of 11 or 12 above it is a repository this prikk reads. It refuses what every reader refuses, with the same ids: a lost or damaged marker (naming `prikk format upgrade`), a number this prikk does not read, no repository.

See [Release Compatibility](release-compatibility.md).

**A lost format marker.** `.prikk/FORMAT` absent or empty is one of two states, and every command says which. An **`init` that did not
finish** (`.prikk` holds only what `init` creates, each file empty or with the bytes `init` writes there, and nothing else): the sentence names
`prikk init`, which finishes it and writes the marker last. A **repository that lost its marker** (anything else, an unknown file included):
`init` refuses and writes nothing, and the sentence names `prikk format upgrade`, which takes the writer lock, runs the same verification, and
writes the marker through a temporary file and a rename: **format 12 where the chain's anchor (`.prikk/anchor/trust.container`) is there and the log of work taken back is there or the chain holds the record that retires an AUTHOR key; format 11 where the anchor is there and the chain holds the record that moves a retired key's point earlier; format 10 where the anchor is there,
whatever it holds, and format 9 where it is not** (a record only format 11 or only format 12 holds proves the format, so the chain decides). **Two `init`s started at once** in one directory can leave a loser: when it met a
name the other had just made, or an entry the other had just renamed, it exits `1` and says so (`another `prikk init` was creating <path> at the same moment; run `prikk init`
again, which finishes the repository (if it fails the same way with no other `prikk init` running, something else is changing <path>)`; under `init --format json` it is a `refusal-v1` document with `"command": "init"` and `"refusal": "concurrent-init"`,
as every `init` refusal is); a rerun of `init` finishes the repository. A loser that finds no marker over a state that is not a killed `init`'s says both branches:
*if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, the format marker is
lost* (and the way out above). No other command's lost-marker sentence says this. It claims no earlier number, because none can be read back; formats 6 and 7 are subsets of 8,
so history and keys are not changed. Before it writes 10, 11 or 12 the anchor is held to the chain and the witness must be there (else
`PRIKK-TRUST-CHAIN-BROKEN`'s sentence, nothing written), and an anchor more than one record behind the chain is brought level, which the `note:` says with the record counts (*it brought from 1 record to 3*), naming the anchor only where it wrote it. At 9 it
prints a `limit:` line: a format-10 repository that lost its anchor as well reads the same, and the anchor no longer protects it until
the run again moves it to 10. A failed verification refuses, naming a sound copy to restore
(`prikk verify` cannot run without a marker). `prikk unlock` opens such a repository too, because a killed `format upgrade` leaves its lock.

Where `init` or `setup` finds no worktree record **and the repository holds nothing** (no published ref, nothing queued), it takes the
active lock, looks again and writes one only if it is still missing: beside a `branch switch` it waits and leaves the record that
switch wrote. Over published history or a queued commit it writes none, since the record says what the worktree holds and neither command
looks (an older `init` wrote one there: [what older releases left](release-compatibility.md#what-older-releases-left)).
Over a lock a killed run left, both refuse naming `prikk unlock`, and the same command finishes after it.
Two `init`s at once meet at that lock too: the second waits for the first, or, with the wait off, refuses over it.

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
visible name are valid stored history. See [Path and Worktree Safety](path-safety.md).

**Refusals about refs and repositories.**
- **A ref that does not exist.** A command that reads an existing ref's state refuses an absent name
  before anything else with `precondition not met: ref <name> does not exist in this repository` (exit
  `1`), adding a sentence when `remotes/<name>` exists. That covers `log` and `worktree-status` given
  `--ref`, every `checkout` mode, `inverse-plan`, `rollback-preview`, `rollback-draft`,
  `rollback-draft-verify`, `merge-evidence`, `merge-plan`, `merge --into`/`--from`, `bundle export`,
  `branch create --from`, `tag create --target`, `branch close` and `branch switch`, which keeps its own
  route sentence.
- **Not refused:** `sync have`, `sync build` and `bundle preview` answer an absent ref as a state ("none
  of it"), and `commit --ref`, `seal --ref` and `branch create` create the ref. In a fresh repository,
  `log` and `worktree-status` without `--ref` still report the unpublished current branch.
- **A received ref given to a command that cannot use one** (`checkout`, `inverse-plan`,
  `rollback-preview`, `bundle export`, `branch create --from`, `tag create --target`) refuses with
  `precondition not met: <name> is a received ref`, naming the commands that read received refs (`log`,
  `tree`, `cat`, `diff`, `extract`, `merge-evidence`, `merge-plan`, `bundle preview`) and, for a received
  branch, the way to work on it: `merge --allow-no-audit --into <branch> --from <received>` when the local branch of that name exists, else the
  `--adopt` imports ([troubleshooting](../guide/troubleshooting.md)).
- **`branch create --from <block id>`** makes a branch at a block **a local branch or tag reaches**
  (the block is in the ancestry of a `heads/*` tip or of a tag's block; a received ref's history does not
  count). The block id is resolved by the same point resolver `cat`, `tree` and `extract` use: an id the
  store does not hold refuses with `block <id> is not in this repository`, and an id of another kind with
  `object <id> is a patch, not a block` (or a ref-state, and so on). A block held **only through a received
  ref**, or **reached by no ref at all** (after `received remove`, say), refuses by name, with exit `1`
  and before anything is written: publishing a local branch there would take in history without the trust
  checks `archive import --adopt` makes. The refusal names the received ref(s) that hold the block and the
  way forward, `prikk archive import <the archive that carried it> --adopt` or `prikk bundle import --input
  <the bundle that carried it> --adopt`, after which the same command succeeds (an adopted branch needs a
  name free here; where a local branch of that name exists the delivery stays under `remotes/`). The received
  index records no arrival route, so the refusal names both importers, and `prikk sync seal <ref> --claim
  <id>` for a block sealed here. The RefState written is the one a ref route writes (`update_seq: 1`,
  no previous RefState, no attestations, open). When the new branch is the unborn current branch, a file
  in the way of the block's files refuses before the publish, as it does for a ref.
- **A closed branch.** `prikk branch reopen heads/<name>` opens it again, **with the same target**, and prints *reopened branch heads/\<name\> at block \<id\>; nothing in its history changed*: it publishes a new open ref state
  (the next `update_seq`, the closed one as its previous) under the ref's lock, writes no worktree and queues nothing. It refuses a branch that is
  already open (`branch heads/<name> is already open; there is nothing to reopen`), one that does not exist, and **one whose history carries work of a signer the repository has
  removed** (a block anywhere in it, not only the tip; a signer that was *retired* is accepted), counting the findings and naming the first with its ways out, **told apart by what happened to the key**: a key removed by mistake or whose holder left is added back (unless it was retired under another id) and `retire`d, then the reopen is run again; **a compromised key is never added back**: `heads/<name>` stays closed and the message **names the newest block of the branch whose whole history the repository trusts** to make a new branch from (`prikk branch create heads/<new> --from <block>`), or says that no block is free of that work and names no command. Until it is
  run, every command that would extend the branch refuses **before its first write** with `heads/<name> is closed; `prikk branch reopen
  heads/\<name\>` opens it again` (exit `1`; `branch-closed` is that refusal's `refusal-v1` id, which no writer prints, since none has a `--format json` form): `seal`, `merge --into`, `sync seal`, `commit` (the current branch or
  `--ref`), `rollback-draft --append-inverse` and `branch create` over the closed name. A closed *current* branch refuses a writer that defaults to it with that sentence, then the way to work on another branch; **a command that does not
  write to the branch reads it**: `log`, `worktree-status`, `tree`, `cat`, `diff`, `extract`, every `checkout` mode, `inverse-plan`, `rollback-preview`,
  `rollback-draft-verify` and `bundle preview` answer without `--ref` exactly what they answer with `--ref heads/<name>`, and so do `branch create` without `--from` (as `--from heads/<name>`) and `doctor --rebuild-caches` (they write
  a new branch and derived caches, not to this one). Only `commit`, `seal` and `rollback-draft --append-inverse` refuse a closed current branch they default to. **Every report names the branch `.prikk/current-branch` names, open or closed**: `status`, `log` and `worktree-status` print *current branch: heads/main (closed)* and give `"current_branch": "heads/main"` in `--format json`; `branch list --all` stars the row and gives it `"current": true` beside `"closed": true`. Exit `0`. A pointer naming a ref that does not exist keeps the *unresolved* line, `null` and no star. **Reporting it is not defaulting to it:** what the commands do is unchanged. Not refused, because they do not extend the branch: `branch create --from` and `tag create --target` of it,
  `merge --from` it, `uncommit`, `ref complete`, the `--adopt` imports, and every reader. **`mv` still works on a closed current branch** (it moves the file and declares the rename, and extends no branch): the next commit takes the rename and must name an open branch, `prikk commit --ref heads/<open>` then `prikk seal --ref heads/<open>` (a plain `commit` refuses with the sentence above), and `branch switch` refuses, naming the rename declaration, until `prikk mv <new> <old>` takes it back. **Closing is not a lock against a key holder** (a
  holder of a trusted signing key can publish whatever the key may publish, including a reopen), and an older prikk opens a closed branch by sealing onto it ([what older releases left](release-compatibility.md#what-older-releases-left)).
- **A path with no repository** refuses as a precondition naming that path ("no prikk repository at
  \<path\>"), decided when the repository is opened, in every command that opens one. **So does a `.prikk` that is a
  symbolic link**: *.prikk is a symbolic link (to \<target\>); prikk does not follow one for its repository
  directory: use the directory itself (run prikk where it is, or move it here)*. **And so does a `.prikk` that is not a directory at all**: *.prikk is not a directory (it is a regular file); prikk keeps a repository in a directory named .prikk: move the file out of the way to use prikk here*, naming the kind (*a regular file*, *a FIFO*, …); the file is never read or changed, and the advice is to move it, never to delete it.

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

**What a writing checkout checks under that lock.** Without `--ref`, it reads the current branch after it has the lock, so it writes
the branch that is current when it writes. And it refuses before its first write where it would leave a file of the worktree's recorded tree
(with no record, the current branch's) that its ref does not have: ``refusing to materialize: <ref> does not have <n> file(s) this worktree was last written with, …``, naming the
files, `prikk branch switch <ref>` or `--patch-materialize-delete` where either removes them, and moving them aside
([checkout](../guide/checkout/checkout.md#a-checkout-leaves-no-file-of-another-tree-behind)).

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
    branch, where that branch has history, as an older `init` wrote it ([what older releases left](release-compatibility.md#what-older-releases-left)). The branch itself is then what is being left, as with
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

**`sync seal` judges a claim against the target ref's own history.** A claim's patches count as
already sealed (`claim <id>: <ref> was already fully sealed -- no-op`) only when a block reachable
from `<ref>`'s current tip carries them; a block some other ref sealed does not count, so the line is
never printed for a ref that does not hold the patches. And a claim whose `parent_block_ids` name a
block that `<ref>`'s tip does not reach is refused before anything is written, whole batch included:
sealing it would put the patch on whatever the tip happens to be and drop the history the claim was
made on. The refusal is `error: precondition not met: sync seal <ref>: claim <id> builds on block
<id>, which <ref> does not reach (<ref> has no history yet | is at block <id>) …`, exit `1`, with no
`refusal-v1` document (`sync seal` has no `--format json`), `.prikk` unchanged, and a way out: when a
local branch reaches that block, `prikk branch create <ref> --from <branch>` (for an unborn `<ref>`)
or `prikk branch create <new-branch> --from <branch>` and seal onto it (for a `<ref>` that exists but
is behind that history or on another line); when no local branch does but the claims for that history are
already accepted here, those claims in lineage order, one `prikk sync seal <ref> --claim <id>` per
claim, then the refused command again; when neither is held, the commands that carry the branch it
belongs to first (`sync have`, `sync build`, `sync accept`, `sync seal`), then `prikk branch create
<ref> --from <that-branch>`. "Reaches" is judged by patch, because block ids differ between
repositories by design: a parent counts as reached when its id is in the tip's history, or when every
patch of its own ancestry that this repository can name (from the block when held, else from the
claims held for it) is already in the tip's history. A parent that is neither a held block nor the
subject of a held claim cannot be judged and is not reached. A batch that carries a branch's whole
chain, in a file, onto an unborn `<ref>` seals it claim by claim and passes, since each claim's
parent is the one before it.

**`bundle import` classifies a delivery against the pointer it would replace, and `bundle preview` against that pointer and against the local branch,
in six classes:** `no-local-history` (nothing to compare against), `already-at-tip` (identical to
what is already there), `rollback` (the delivery is older than what is already there),
`fast-forward` (the delivery extends what is already there), `diverged` (both sides moved since a
shared point), and `does-not-connect` (no shared history at all). `bundle import --format json`
reports this as `"class"`, and beside it `"ref_state_chain"`: `"extends"`, `"older"`, or `"unrelated"` — how the delivery's own publication
history relates to the pointer it would replace, which can disagree with the class above (a
`fast-forward` by content can still be `"older"` in its own publication history). `bundle preview --format json`
reports the same two against the local branch (`local_ref`), `"class"` beside `"connectivity"`, which has five values (`already-at-tip` and `rollback` both read
`"already-included"` there), and reports the same two against the received pointer, as `"import_class"` and `"import_ref_state_chain"`.
- **A bundle or archive declares its sending repository's format, and the receiver checks it.** `bundle import`,
  `bundle preview` and `archive import` refuse an artifact from a repository of **format 8 or later** when the receiving repository is format 6 or
  7, before any object, journal or pointer is written: the message names both formats, `prikk format upgrade`, and that a prikk
  older than this one cannot open a format-10 repository (a plain upgrade moves a repository to the default format, 10). It is a precondition (exit `1`), not damage, and an upgrade followed by the
  same import succeeds. An artifact from a format-6 or format-7 repository is received by every format. A declared format this build
  does not know is refused by `bundle verify`, `bundle preview` and `bundle import` as `archive verify` does. That refusal is **not damage**: the file's checksum was sound and a
  different version of `prikk` may have written it, so the sentence says so (`… which this build does not know how to read; that is
  outside what this version … so this is not damage`).
  `verify` has no receiving repository, so it checks only the number.
  Every artifact from a format-8 repository declares 8, even one with only ASCII paths, **and so does one from a format-9, format-10, format-11 or format-12 repository** (the trust chain never travels, so
  nothing an artifact carries needs 9) (the declaration is the repository's, which
  costs nothing to read; the archive writer does not decode history). Under `--format json`, `bundle import`, `bundle preview` and
  `archive import` print a `refusal-v1` document for both refusals, with `"refusal": "repository-format-too-old"` for the first and
  `"refusal": "outside-version-rule"` for an unknown declared number (the table below); stderr and exit `1` are unchanged.
- **`bundle import` refuses a `rollback`, a `diverged` delivery, or one that `does-not-connect`,
  whenever a received pointer already exists for that name** — naming the class, exit `1` — unless
  `--allow-non-fast-forward` is given. A delivery with no existing pointer to replace, or one that
  is `already-at-tip` or a genuine `fast-forward`, is never refused on this ground.
- **`bundle verify`, `bundle preview` and `bundle import` (plain or `--adopt`) refuse a bundle that carries an object its own ref does not reach, or a block or ref-state with no
  maintainer signature, before the first write (0.70.0).** A ref reaches the ref-states of its chain and the attestations each requires, a tag and its block, the blocks of its
  history (parents and a merge's baseline), each block's patches, the blobs the patches name, and a checkpoint's blob and the content blobs its manifest names; where the walk meets
  an object the bundle leaves out and this repository holds, it goes on through that one. The refusal names the object, says that nothing in the bundle names it (or that it has no
  maintainer signature), that the file is damaged or was not made by `prikk bundle export`, and to ask the sender for it again; it writes nothing. Every bundle `prikk bundle export`
  makes passes (0.60.0 to 0.70.0, run). `bundle preview` and `bundle import`, with or without `--adopt` and whether or not anything advances, also refuse a new patch whose AUTHOR signature does not verify against the keys this repository
  holds and the keys the bundle carries, before the first write (a damaged carried key reads the same way: the sentence says *patch … whose author signature does not verify*); a signature with no
  key anywhere to check it against is not a failure, and a key id the bundle binds to a second key keeps its own refusal (`author-key-conflict`).
- **An `already-at-tip` delivery whose own publication history reads `"older"` writes every object
  it carries, but leaves the received pointer itself unchanged, and exits `0`.** The content is
  identical either way, and moving the pointer backward would only make its own publication
  history read incorrectly later; the text form says plainly that the pointer was left as it was.

**`bundle import --format json`: `bundle-import-report-v1`.** On success it carries the same
fields the text form already prints — `ref_name`, `ref_state_id`, `object_count`,
`written_object_count`, `merged_object_count`, `dropped_signatures` (each
`{"object_type", "object_id", "key_id", "reason"}`, the same four-field shape `archive import`'s
own `prepo-import-report-v1` already uses for this type), `recorded_author_key_count` — plus
`class` and `ref_state_chain` (the same names and values as `bundle-preview-v1`'s own fields,
above) and `pointer_updated` (`false` only for the `already-at-tip`-with-`"older"` case just
described, which writes every object but leaves the pointer itself untouched).
- **On a refusal, `bundle import --format json` prints a `refusal-v1` document** (the same shape
  `extract`'s own `refusal-v1` uses, see below) with `"command": "bundle-import"`, to stdout, on
  stderr and the exit code otherwise unchanged. The three refusals above are `"refusal"`: `"rollback"`, `"diverged"` and
  `"does-not-connect"`; the two described further below are `"forged-publication-signature"` and `"outside-version-rule"`; a format the
  receiver is too old for is `"repository-format-too-old"`; a damaged or cut bundle is `"input-undecodable"`, and the other ids are those
  every command shares (*Every command with a JSON form prints `refusal-v1`*, below). `"reason"` is always `null`.

**`bundle export --with-ref-log` (0.70.0) carries the sender's own signed ref-log records, one for each state of the branch.** The bundle's
manifest then names the scope `single-ref-with-ref-log`, and the records travel after the objects in the same list. Without the flag the
bundle is byte for byte what it was. A branch only: a tag is refused. A state whose record this repository does not hold (an interrupted
publication) refuses the export before anything is written, naming `prikk ref complete <ref>`, which the sender runs, since it holds the
key. `bundle verify`, `bundle preview` and `bundle import` say how many records the bundle carries (`ref-log records:` in the text,
`ref_log_record_count` and `manifest.scope` in the JSON), (`object_count` counts objects, not the records, which `ref_log_record_count` counts beside it; `ref_state_count` says how many states the bundle carries, and `ref-log records: K carried, for K of N states` says when a bundle has records for some only), and **a plain `bundle import` stores none of them and moves no branch**: the
history lands under `remotes/` as it always did. A bundle whose records contradict their own RefStates (a record for another ref or for a
state the bundle does not carry, two records for one state, an unsigned record, a field that disagrees), or that carries records under the
scope that does not declare them, is refused whole by all three commands. **prikk 0.69.0 and older refuse a `--with-ref-log` bundle outright**
(`bundle manifest declares unknown scope tag 1`) and write nothing; that refusal reads like damage and is not.

**`bundle import --adopt` of a bundle that carries those records advances a branch the receiver already holds (0.70.0).** The delivery must extend the
local tip: the tip is a state of the delivered chain, every state after it is signed by an adopted maintainer key, and so is the record for each of them,
and the history replays. The records are then published **unchanged**, so no seed of the receiver's is read (**except** where a delivery whose tip block holds the branch's own moves the branch by one state of its own, below) and a repository with no key of its own
(a forge) can follow a branch. A bundle with no records is published under the receiver's own key, **for an existing branch as for an absent one**, and the two are never mixed in one
import; a receiver with no key that can sign is refused before anything is written, with a sentence that names asking the sender for `--with-ref-log` first
and `prikk setup` second. A delivery that both advanced from a shared state, shares no state, is signed by a key not adopted here, has a record signed by
one, meets unsealed work for the branch, a dirty worktree, a closed branch, or would close the current branch, **lands under `remotes/`** with the
reason and the way out, and moves nothing. **Every way out is chosen by whether this repository has a maintainer key that can sign here** (one
configured, with its seed, and adopted here): `prikk merge`, `ref complete` and `branch reopen` sign, and a repository with none is told what the
sender does, or plainly that nothing here can. A branch that already holds the bundle's tip, or a state that contains it, has **nothing to adopt**, and no
`remotes/` pointer is written. **An adoption removes the received pointer `remotes/<ref>` when the adopted chain contains its state, or when the branch holds every block the pointer names** (0.71.0: it then says nothing the
branch does not); one that names a block the branch lacks stays and is named. **A delivery replaces a received pointer with no flag when the local branch holds every block the pointer names** (0.71.0); `--allow-non-fast-forward` keeps its one meaning, and the refusal says it: the pointer holds work the local branch does not (merge it first).

**A delivery whose tip block holds the branch's own tip block moves the branch (0.71.0).** The delivery does not reach the local tip, but its tip's block holds the local tip's block (through any parent: a merge made on the other machine holds this machine's work). `bundle import --adopt` then moves the branch to it by **one state of its own**:

- **What it publishes:** one new state after the branch's last, signed with this repository's maintainer key, by the path every publication takes. A bundle that carries records reads no seed otherwise; here the key is opened for this one state.
- **Only when all of this holds:**
  - every new Block and every delivered state is judged as an adopting import judges it (one unadopted, unsigned or retired signature anywhere in them, a side parent of a merge included, moves nothing);
  - the advance check of `delivered-history-fails-verify` passes;
  - neither the local branch nor the delivery's tip is closed (a close is never undone);
  - there is no queued work for the branch, and the worktree rule is today's;
  - this repository has a maintainer key that is adopted here. **A repository with no key cannot sign it: the sentence it had stands.**
- **What it says:** *heads/main: moved to block B (it holds yours: A), published with your own key as one new state*, and that the sender's chain is not published here and no `remotes/` pointer is written for it. The two chains stay two and the blocks are one, so every later delivery between the two is again this one state, never a refusal.
- **What it leaves alone:** a delivery whose tip block is the branch's own is nothing to adopt and writes nothing (what this import wrote, sent back, is that: no ping-pong); one whose tip is behind the branch, or beside it, moves nothing. `archive import --adopt` does not do this, and a plain `bundle import` never moves a branch.
- **Where to read it first:** `bundle preview --adopt` says it in text (*would land: heads/main (a local branch, moved to block B (it holds yours: A), published with your own key as one new state)*) and in JSON (`import_adoption.moved_to_block`, `import_adoption.held_block`, `import_adoption.sender_ref_state`, `null` where the branch would not move so; `advanced_states` is `0`). `bundle import --format json` has the same three as `moved_to_block`, `held_block` and `sender_ref_state`.

**An adoption that extends the branch is not judged against a received pointer** (it writes none), so
a stale `remotes/<ref>` does not make it need `--allow-non-fast-forward`. **A delivery that both advanced from a shared state, and that holds neither tip, is joined by a merge on one side**: a merge adds a state to the chain of the repository it is made in. Since 0.71.0 the other repository, **if it has a maintainer key of its own, takes that merge the way described above** (the branch moves to a block that holds its own); a repository with none cannot sign it, and for that case the sentence names the order: with a key, merge here, then the other maintainer adopts this repository's
`--with-ref-log` bundle in a new repository and works from it; without one, the other maintainer does that in a new repository, merges there, and sends a
`--with-ref-log` bundle, which this repository adopts. A dirty worktree names *restore those files* only, where this repository cannot sign.
`bundle preview --adopt` says the same, in one line: where the delivery lands, and how many states it advances and by what it is published
(`import_adoption.advanced_states`, `import_adoption.published_with`); the received-pointer class line is printed only when it lands as received. Where the branch already holds the delivery it says *bundle import --adopt of this delivery: heads/main: nothing to adopt*, with the reason under it, and no class line.
**A `bundle import --adopt` that was stopped is finished by the same import again, files included:** where the branch is the current branch and holds the bundle's tip (or is ahead of it), the import writes the files a stopped run did not write, and says *nothing to adopt* (or *finished the interrupted publication, with the sender's records* where it also finished the publication) and *materialized into the worktree: …*; where you changed one of the files since, it writes none of the files (a publication still to finish is finished), exits `0` and names the way (*for each of these files that you changed, keep a copy of your changes elsewhere and put the file back as heads/main holds it (`prikk cat --path <path> --ref heads/main --output <path> --force`; a file moved aside reads as missing, and the next run refuses it, unless heads/main has no such file), then run `prikk branch switch heads/main`*).

**A file the stopped import itself wrote is not a change of yours, whatever the delivery did to it** (created, edited or deleted): the same import again finishes the files, and only a file that holds something else than the stopped run left is named *modified*. **A file or a link where the delivery needs a directory** (`d` a file, the delivery holding `d/x.txt`) is refused before the first write, in `bundle import --adopt` and in `bundle preview --adopt`, naming it: *d/x.txt (it needs d to be a directory, and that is a file here); move them aside before adopting heads/main*. **`bundle import --adopt` of a tag**, with no key of the receiver's, says that a tag is not adopted and names the import without `--adopt` (it keeps the tag as `remotes/tags/<name>`); it does not name `--with-ref-log`, which `bundle export` refuses for a tag. **A delivery that closes the current branch**, in a repository with no maintainer key and no other branch, says that making a branch signs a state and whose command that is.

**`bundle import --adopt` lands a delivered branch as a real local branch, under the same conditions
`archive import --adopt` holds.** A bundle carries RefStates, and no RefUpdates unless it was made with `--with-ref-log`: so adoption is by the receiver's
own signature, never by trusting the sender's, or, for a bundle with the sender's signed ref-log records, by those records and no key of the receiver's:
- **What is checked, before the first write.** Every RefState in the delivered chain (the tip and each
  predecessor, carried by the bundle or already held) must carry a MAINTAINER signature by a key this repository
  has adopted, through the predicate `verify` uses, and the oldest must have no predecessor. The receiver's own
  maintainer key (the one `--adopt` signs with) must be adopted here too (a bundle made with `--with-ref-log` is
  published by the sender's own records instead, and reads no key of the receiver's). The ref must be absent as a
  local branch, or a branch the delivery extends (above); no queued work may own the name, and a non-fast-forward
  against a received pointer of the same name refuses unless `--allow-non-fast-forward` is given. When the branch is the current branch, a dirty worktree or a
  file in the way of the block's files refuses. Each of these leaves nothing written.
- **What it writes.** The receiver signs a `RefUpdate` over each delivered RefState, oldest first (the shape
  `ref complete` writes; for a bundle made with `--with-ref-log` the sender's own records are published instead), so the local ref log reads as a published branch; the original signers stay on the
  RefStates; no MAINTAINER key is trusted by the import. **No `remotes/` pointer is written for an adopted
  branch.** When the adopted branch is the current branch it is materialized into the worktree (`materialized
  into the worktree: files written: N, unchanged: M, deleted: K`).
- **A delivery that cannot be adopted is not refused for that**: it lands under `remotes/<ref>` exactly as
  without `--adopt`, and the report says why in a typeable sentence (`not adopted: …`): a local branch of the
  name exists that the delivery does not extend (`prikk merge --allow-no-audit --into heads/<name> --from remotes/heads/<name>`, or `prikk setup <new-dir>`), a signer this repository has
  not adopted (`prikk trust maintainer add --key-id <id> --public-key <hex>`), a signature that does not
  verify (`prikk verify`), a chain the bundle and this repository do not hold in full, or a ref that is not a
  branch (tags stay received).
- **`--format json`** adds `landed_as` (the local branch when adopted, else the `remotes/` name), `adopted`,
  `remote_reason` (why it was not adopted, or `null`), `advanced_states` and `published_with` (how many states it published, and with the sender's records or your key),
  `removed_received_pointer` and `kept_received_pointer` (the received pointer an adoption removed, or left because the adopted chain does not contain it),
  `moved_to_block`, `held_block` and `sender_ref_state` (set when the branch moves to the delivered block because that block holds the branch's own tip) and, for the current branch, `materialized_into_worktree`
  and `materialized_*` counts, the names and meanings `archive import --format json` carries per landing; each field is in [JSON output](json.md#bundle-import-report-v1).
  Additive within `bundle-import-report-v1`.
- After an adoption, `branch create --from <block id>` and `tag create --target <block id>` work at any block of
  the adopted history, because a local branch now reaches it.

**`archive import` applies the identical classification and refusal to its own landings, plus
`--adopt`.**
- **A received landing** (the default, and `--adopt`'s own fallback for a ref it did not adopt)
  classifies against the received pointer of the same name and refuses a `rollback`, a `diverged`
  landing, or one that `does-not-connect`, naming the class, exit `1`, unless
  `--allow-non-fast-forward` is given — the same three names and the same flag `bundle import`
  uses. A landing with no existing pointer to replace, or one that is `already-at-tip` or a genuine
  `fast-forward`, is never refused on this ground, and an `already-at-tip` landing whose own
  publication history reads `"older"` leaves the received pointer itself unchanged, the same as
  `bundle import`.
  Every planned landing is classified against the local repository before anything is written at
  all, not only after every carried object has already landed, so a refusal leaves the repository
  exactly as it was found: no object written, no unfinished import record behind. A refusal raised later, once the import has written its first
  object (a file that changed since the check: *the archive changed while it was being imported*), cuts the import back itself before it exits,
  and leaves the repository as it was found; a kill during that cut leaves the unfinished import record. Resuming an
  interrupted import (after a real crash, say) still works the same way, and still catches the
  rarer case of the pointer moving again in the gap before the resume.
- **`--adopt` also checks the received pointer already held at the name a ref would otherwise land
  under** (`remotes/<ref>`), before adopting it as a real local branch. The same three classes
  refuse the same way, under the same flag. When the flag lets the adoption through anyway, the
  landing's own `"remote_reason"` names the class, even though adoption itself succeeded — the one
  case this field carries something other than why a ref fell through to `remotes/` instead of
  being adopted. When a local branch of that name already exists, `--adopt` lands the delivery as
  `remotes/<name>` instead, classified against the received pointer only (often `no-local-history`), and the report says that a local branch of the name exists, that adopting onto it is not done, and where the history is kept. The
  local branch is neither compared nor moved, and the class id is unchanged.
- **`--format json` reports the same classification `bundle import --format json` does.** Each
  entry in its own `"landings"` array carries `"class"` and `"ref_state_chain"` (the same names and
  values described above, for every landing, not only a refused one), and a refusal prints the
  same `refusal-v1` document described above, with `"command": "archive-import"`.

**The `refusal-v1` ids of the exchange commands** (`"reason"` is `null` for all of them; `"message"` is stderr's text without its
`error: ` prefix; stdout holds that one document and nothing else):

| `refusal` | `bundle import` | `bundle preview` (*listed*: in `import_refusals[].id`; *yes*: a `refusal-v1` document) | `archive import` | meaning |
|---|---|---|---|---|
| `rollback`, `diverged`, `does-not-connect` | yes | listed | yes | the delivery's relation to the existing received pointer, without `--allow-non-fast-forward` |
| `forged-publication-signature` | yes | listed | yes | a delivered tip's MAINTAINER signature names an adopted key and does not verify |
| `outside-version-rule` | yes | yes | yes | a path this version's rule refuses, **or a repository format number this build does not know**: a different version of `prikk` wrote it, and it is not damage |
| `repository-format-too-old` | yes | yes | yes | the artifact comes from a repository of format 8 or later, or carries a non-ASCII path whatever it declares, and this one is format 6 or 7; `prikk format upgrade` moves it, and nothing was written |
| `delivered-history-fails-verify` | yes (`--adopt`: an advance, **and from 0.71.0 a first adoption**; `archive import --adopt` of a ref new here; `merge` of a received branch) | listed (`would refuse`, with no *applies cleanly* beside it) | yes (`--adopt` of a ref new here) | 0.70.0: an object the advance brings (a Block reachable from the new tip and not from the branch's own, with its Patches and checkpoints) would fail `prikk verify` there; the message names the object and `verify`'s reason, and nothing was written or stored. **0.71.0:** the same check, with no base, judges a first adoption and an archive's adoption of a ref new here, and a `merge` judges what it takes from a received branch (every Block the received branch reaches that the branch merged into does not); the message names the way that still reads the files: the same import without `--adopt`, then `prikk extract --ref remotes/<ref> <dir>` or `prikk cat --ref remotes/<ref> --path <file>` |
| `worktree-files-in-the-way` | yes (`--adopt`) | listed (`--adopt`) | yes (`--adopt`) | files the current branch does not track are where the write would put its files (0.67.0); the message names them, and nothing was written |

`bundle preview` has `"command": "bundle-preview"`. `repository-format-too-old` is true of the receiving repository's state, so the
sentence beside it names the command that changes the state. Every other refusal of these commands (a damaged artifact, a digest
mismatch, an author-key conflict, and so on) prints a document too, with an id every command shares (`input-undecodable`, `input-not-found`, `lock-conflict`, or the fallback `refused`: *Every command with a JSON form prints `refusal-v1`*, below).

**`archive export` leaves out what nothing reaches (0.71.0).** *Reached* is `verify`'s own walk: every local ref's state, every received ref's, accepted work not yet sealed, and what the trust chain names (a retirement's point); a tag is reached when a reached ref-state names it. Claims and attestations travel. What `verify` lists as `unreached_objects` is left out, and so is the earlier of two records of one block or ref-state (`verify` judges the later); the export prints `` left out: N object(s) that nothing reaches (kinds); `prikk verify` lists them; a copy of .prikk/ keeps them `` (only when N is not 0), `` accepted, not sealed: N patch(es) are carried; `prikk sync pending` lists them `` (only when N is not 0) and, in `--format json`, the `left_out` object. **The filter applies only when the walk finished and nothing it relies on is damaged.** What `verify` calls a leftover of a stopped write (half a record at the end of a container, or bytes between records that a later write overran) is not damage: it does not stop the filter and it is not carried. What `verify` calls failed (a record that does not parse and that the object index names, an index entry whose record is not there), an object that cannot be read or is named and not held, a pointer or index file that cannot be read or disagrees with the ref log, or a received index whose file is gone while a ref-state nothing reaches is held, leaves nothing out: the sections are what 0.70.0 wrote, and the export prints `not filtered: <why>. This archive carries everything the repository holds, so content that was taken back (…) may be in it`. What only the trust chain names and this repository was never given (a retirement's point on a branch that is not sent to you) is not a hole, unless a container holds a record of it that the object index lost. **Two things an append-only file cannot say**, and the export says so in a `note:` line (JSON: `left_out.cautions`) while it filters: a received index that ends in a partial record, or that holds no ref when no `received remove` emptied it **or** when a ref-state nothing reaches is left out that no `received remove` took away (a remove's run in the recovery log names the pointer it took away; one that was cleared names nothing), while a ref-state nothing reaches is left out. A stopped import leaves exactly those bytes, so does a received index that lost its records; if a received branch is missing from the archive, it was named there. No format change: a release from 0.60.0 reads the archive.

**`archive export` refuses for an object over 256 MiB, even when nothing reaches it** (after `uncommit`, say): ``export refuses: the blob container holds a record (position N) declaring more than the per-object bound of 268435456 bytes -- `archive import` would refuse it too; this repository cannot be archived as is``. What works is `bundle export --ref <branch>`, then `bundle import --adopt` in a new repository: see [backup and restore](../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit).

**`uncommit`, `received remove`, `sync accept` and (0.72.0) `sync unaccept` say that the content stays** in this repository's store and that no command removes it; an archive imported into a new repository is the way to a store without it ([backup and restore](../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit); for an object over 256 MiB, which `archive export` refuses, the way is `bundle export --ref <branch>` and then `bundle import --adopt` in a new repository). If a commit held a password, change the password.

**`archive import` and `archive verify` refuse a `Patch` whose own operations do not decode,
before anything is written** — the identical check `bundle import`'s own admission runs. All three
commands apply the same check, so a change `bundle import` would refuse is refused by
`archive import`/`archive verify` too, never landed or reported as internally consistent.

**One case is held, not refused: a carried `Patch` outside this version's path rule that no ref the archive carries
reaches.** An archive written by 0.70.0 or earlier carries every stored object, so the backup of a repository whose `received remove` left such a patch
unreached carries it too, and that repository's own `verify` passes (since 0.71.0 `archive export` leaves such a patch out). `archive verify` and `archive import` judge the patch by
the same rule `verify` does: reached by a carried ref, it refuses the archive as above; reached by nothing, it is admitted and held
as an unreached object, with a `warning: patch <id>: a path in it is outside what this version …` line saying that nothing the archive
carries reaches it, so it is held as an unreached object and this is not a failure (and `"unreached_outside_version_rule":
["<id>"]` in `--format json`), and the receiving repository's `verify` then passes with the warning for the block, as the
source's did. Damage (an empty path, say) is never held.

**`archive verify` reports each carried maintainer key's real status in the receiving repository.**
Both the text form and `--format json`'s `"status"` field carry one of four fixed strings, computed against the repository `archive verify` runs from, never against the
archive's own carried trust policy: `"adopted"` (the same key id and the same public key are
already adopted here); `"carried, not adopted"` (this key id is not adopted here at all);
`"carried, conflicts with an adopted key"` (this key id is adopted here, but under a *different*
public key); or `"carried, not checked against a repository"`, for either of two cases: `archive
verify` is run outside any repository at all (silent, with nothing to check against), or a
`.prikk` is present but could not be read — a corrupted `FORMAT` marker, or a corrupted
trust-policy container — which also prints exactly one line to stderr naming that a repository is
here but unreadable. This is reporting only — the archive's own internal-consistency check, and its exit code, are
unaffected either way, exactly as for the existing carried-key listing this refines; trust remains
the receiver's own adopted set, never the archive's.

**`bundle import` and `archive import` refuse a forged MAINTAINER signature on any Block or RefState
they would admit, before anything is written.** A signature that names a key id this repository has
adopted but does not verify against that key (a forgery, or another maintainer who happens to use the
same key id) refuses the import — checked on every Block and RefState the delivery carries, not
only its tip, each once — with the same check `verify` and `seal` apply to publication objects
(`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`). The message names both possible causes and a route
for the honest one: the sending maintainer signs under a distinct key id (`prikk key generate --out
<path>` makes one, pointed at by `PRIKK_MAINTAINER_SEED_FILE`; on Windows `prikk key generate`, saved as it prints), and the
receiving repository adopts that id with `prikk trust maintainer add --key-id <that id> --public-key
<its public key>`. Two installations that share the legacy default id `maintainer` ([a seed with no key-id file](release-compatibility.md#what-older-releases-left)) refuse a
delivery between them here instead of importing and failing a later `verify`. A signature
by a key this repository has never adopted is a different condition
(`PRIKK-TRUST-PUBLICATION-UNTRUSTED`) and is not refused: that history still imports, untrusted, and
the way to gain trust in it is `trust maintainer add` followed by an ordinary `verify`. Under
`--format json`, the refusal prints the `refusal-v1` document described above, with `"refusal":
"forged-publication-signature"`.

**`bundle preview` reports each sealer's own publication-trust outcome, additively.** Alongside
the existing `"sealed_by"` field (a plain list of signing key ids, reported but never trusted,
unchanged by this), an additive `"sealed_by_signatures"` field lists the same signatures with an
`"outcome"` for each: `"sound"` (the key is adopted and the signature verifies), `"unverifiable"`
(the key is not adopted by this repository at all), or `"invalid"` (the key is adopted, but the
signature does not verify — the same condition `bundle import` refuses on). This is reporting
only, exactly like `"sealed_by"` itself — `bundle import` is still the only thing that acts on it.
The outcomes are for the signatures on the delivered tip, so a `sound` here does not by itself mean
the import will admit the delivery; the next paragraph is what answers that.

**`bundle preview` lists every refusal `bundle import` of the same delivery would raise, in the import's own order.** The import and the preview run **one decision**: the import takes its locks, runs it, raises the first refusal it lists and
applies the rest; the preview runs it with no lock and prints them all. So a preview takes the import's decision-changing flags (`--adopt`, `--allow-non-fast-forward`, `--max-object-bytes`; `--ref`
only chooses which local ref the impact report compares against, and `--format` only the presentation), and answers for exactly the import that
follows with the same arguments. An additive `"import_refusals"` array (the schema stays `bundle-preview-v1`) is `[]` when the import
would admit the delivery. Otherwise each entry is `{"id", "message", "object_type", "object_id"}`, in the order the import meets them, and `message` is the sentence the import prints:
1. an **admission** refusal of an object, found in the import's first pass: `forged-publication-signature` (a held Block or RefState re-sent with an extra MAINTAINER signature by an adopted key that does not
   verify), or `admission-refused` (the signature-count bound, an AUTHOR signature that does not verify), or `store-refused` (the store would not write the object: the same id with a different envelope, an envelope the repository format rejects);
   the first of these in the bundle's own order;
2. **`author-key-conflict`**: a key id the bundle carries that conflicts with one this repository has recorded (a failure to read this repository's own author keys is not this: it is listed as `refused`, as is a damaged container at 1);
3. the **delivery-class refusal** (`id` is `rollback`, `diverged` or `does-not-connect`; `object_type` and `object_id` are `null`), lifted by `--allow-non-fast-forward`;
4. **`forged-publication-signature`, on a new object** (listed once: not again if the same refusal is already at 1);
5. **`worktree-files-in-the-way`** (0.71.0; listed as `adoption-refused` before), with `--adopt`: a file is in the way of the tip; and **`adoption-refused`**, with `--adopt`: the queue owns the branch name, the receiver's maintainer key is not adopted here, and the rest of `bundle import --adopt`'s hard refusals.

**0.71.0: the id a refusal has in the preview is the id it has in the import.** `bundle import --format json` prints every id the preview lists in its `refusal-v1` document (`refusal`): `rollback`, `diverged`, `does-not-connect`, `forged-publication-signature`, **and, since 0.71.0, `author-key-conflict`, `admission-refused`, `store-refused` and `adoption-refused`** (0.70.0 printed the sentence under the fallback id `refused` or `damaged-repository`), and **`worktree-files-in-the-way` for a file in the way of `--adopt` is the id the preview lists as well** (0.70.0 listed it as `adoption-refused`; `adoption-refused` stays for a hard adoption refusal that has no id of its own: a queue that owns the branch name, a receiver whose maintainer key is not adopted). **`archive import` prints the same ids for the same refusals** (`author-key-conflict`, `admission-refused`, `worktree-files-in-the-way`, the class ids, `forged-publication-signature`), and a new one, **`archive-not-consistent`**, where the archive is not what `prikk archive verify` accepts (a signature that does not resolve, a damaged record): stage 0 finds it before any object is written, and 0.70.0 printed `refused`. The sentences are the ones printed before, with `precondition not met:` where they said `integrity error:` for a refused delivery. The text form prints one
`bundle import of this delivery would refuse: <id>` line per entry, the sentence indented under it, and nothing when the list is empty. It is a list because one refusal can hide another:
a class refusal is lifted by `--allow-non-fast-forward` and a signature refusal by nothing, so a user who passes the flag meets the next entry.
With `--adopt` the report also carries `"import_adoption"` (`null` without the flag, and when a refusal above stops the adoption): `{"adopted", "landed_as", "reason", "advanced_states", "published_with", "moved_to_block", "held_block", "sender_ref_state"}`, where `bundle import --adopt` would land the delivery
(`heads/<name>` as a local branch, or `remotes/<name>` with the reason it was not adopted); the text form prints it as
`bundle import --adopt of this delivery would land: <ref> (<how>)`, where *how* says what the landing is (a local branch that is advanced, moved to a block, or already holds it) or `not adopted`; where there is nothing to adopt it prints `bundle import --adopt of this delivery: <ref>: nothing to adopt`.

**What the preview does not do.** `bundle preview` reports every refusal the first pass of `bundle import` raises, **against this repository as it reads it now**; it does not run the second pass's per-object checks (a
frame that changed since, an I/O failure while writing), and a writer that acts between a preview and the import can change the answer (the import holds its locks; the preview takes none and writes nothing).
- **A structurally invalid delivery** (a malformed bundle, a missing object, an object over a bound, a receiver older than the bundle's declared format) makes the preview itself fail, with the import's own sentence and a non-zero exit,
  rather than appear as an entry.
- **`--adopt` on a preview does not read your signing seed.** It takes the maintainer key id you have configured (the key-id file or `PRIKK_MAINTAINER_KEY_ID`) and judges it against the adopted keys; `bundle import`, which signs, is what proves that
  key id is the seed's. A seed file that is absent is reported with the import's own sentence.
- **Two walks remain:** the decision (`bundle import` and `bundle preview`) and `bundle verify`'s, which has no repository and nothing to decide.
- **Cost.** The decision's memory is the import's (flat, about 12 MB); the preview's own peak follows the content, because it replays the delivery to report its impact.

**`bundle preview --ref remotes/<name>` resolves what was actually received at that name.** A
`remotes/…` name answers against the received pointer held under that exact name; if none is held
there, the command refuses by name rather than reporting a misleading "no local history" answer. A
`heads/…` or `tags/…` name is unaffected. `bundle preview` also always reports, in two additional
fields (`"import_class"` and `"import_ref_state_chain"`), the classification `bundle import` of the
identical delivery would actually make — against the received pointer this repository would
actually write to, which is not always the same name a `--ref` comparison asked to inspect. These
are additive and distinct from `"class"`/`"ref_state_chain"` above, which answer only the `--ref`
comparison.

**A path this version of `prikk` does not accept is not damage.** Every reader (`verify`,
`doctor`, `show`, `tree`, `extract`, and `commit` when it replays existing history to derive
state) and every importer's admission check (`bundle import`/`verify`/`preview`,
`archive import`/`verify`) classify a path that fails this version's own path rule (today: a
character in the decode table, see [Path and Worktree Safety](path-safety.md)) distinctly from genuine corruption: the message names the path and says that it is
outside what this version of `prikk` accepts, and that a newer version of `prikk` may have
written it — never "malformed", never "does not decode", and never a roadmap statement about
when the rule might change. `doctor`'s own recommendation for this case says no repair is
needed and to read the repository with a newer version of `prikk`, rather than telling the
operator to preserve the repository and inspect the failing object or block. A worktree file
with such a name, reached while authoring a commit (including from `diff`'s and `status`'s own
worktree scans), is told something different instead: that this version of `prikk` does not
accept that character (`U+200D (invisible format character)`, say) in a repository path, naming the file. Every one of these commands refuses; the
classification and the wording say why. `bundle import --format json` and
`archive import --format json` print a `refusal-v1` document for this cause (`"refusal":
"outside-version-rule"`, the same id `extract --format json` gives).

**A point: a ref or a bare block id.** `checkout`'s read-only modes (`--plan-only`, `--snapshot-plan`,
`--patch-plan` with or without `--content-path`, `--patch-delete-plan`) take `--ref` as a ref name or a
bare block id, 64 lowercase hex characters, resolved by one resolver.
- A block the repository holds resolves whether or not any ref reaches it: an older block on a branch,
  or a block only received history holds. Reading it adopts nothing.
- `block <id> is not in this repository` and `object <id> is a patch, not a block` (naming the type it
  is) refuse as preconditions, exit `1`. A `--ref` value that is neither a ref name (`heads/…`,
  `tags/…`, `remotes/…`) nor 64 lowercase hex is a usage error, exit `2`.
- The modes that write the worktree (`--snapshot-materialize`, `--patch-materialize`,
  `--patch-materialize-delete`) refuse a block id: writing the worktree needs a branch, because the
  next `commit` authors against one.
- The prose header reads `block: <id>` for a block id and `ref: <name>` otherwise; `--plan-only` prints
  `ref-state: <none>` for a block id. `patch-plan-content-v1`'s `ref` holds the value as given, which
  may be a block id.

**`log --ref` and a bare block id.** `log --ref` is resolved by the same one resolver described
above. A block id naming nothing in this repository refuses as a precondition (`precondition not
met: block <id> is not in this repository`, exit `1`); a value that is neither a ref name nor 64
lowercase hex is a usage error (exit `2`, nothing on stdout, `log --ref "<value>" is neither a ref name (heads/…, tags/…
or remotes/…) nor a block id (64 lowercase hex characters)`, the sentence every reader gives, and `worktree-status --ref` the same); and a
block id that does resolve refuses, because `log` shows the publication chain of a ref, not a
block's own ancestry: ``<id> is a block id; `log` does not show history ending at a block -- a block
can have more than one parent, so there is no single next entry to walk; expected a ref name
(heads/…, tags/… or remotes/…)`` (exit `1`; under `--format json`, `refusal-v1` `point-not-found`). `log --ref` never answers a block id with an empty
history.

**The exit rule for a point.** In every command that reads at a point (`log`, `worktree-status`, `diff --from/--to`, `tree`, `cat`,
`extract`, `checkout`): a `--ref` or `--from`/`--to` value that is neither a ref name nor a block id is a usage error, exit `2` with
nothing on stdout; **a well-formed point that names nothing this command can read at is exit `1`, `refusal-v1` `point-not-found`:** an
absent ref, a block id the repository does not hold, a block id of another kind (`object <id> is a patch, not a block`), and a block id
where the command needs a branch (`log`, `worktree-status`). The message says which.

**`show`'s own `state` field, and resolving a pending text edit's path.** Every patch
`show --format json` reports (`show-report-v1`, additive) carries
`"state"`: `"queued"` (found only in this repository's own active WAL), `"sealed"` (named by a
held Block's own `patch_ids` — the same membership `sync pending` subtracts, independent of
whether any ref, local or received, still reaches that Block), `"pending"` (not sealed, but named
by a held recognition claim — the same membership `sync pending` itself reports), or `"unclaimed"`
(held, but sealed by no Block and named by no held claim — a hand-made patch accepted without
ever naming a claim, a crashed or interrupted import's leftover, or, in a repository of format 12, a patch whose every claim `sync unaccept` took back, reads this way; for the last, `"acceptance_note"` is `"taken-back"` and the text says `no longer accepted here: …`, and where the log of work taken back cannot be read it is `"not-known"`). `state` is the
same whichever id names the patch, a block's own bare id included: a patch a rollback or a
`received remove` left unreached by any tip still reads `"sealed"`, because its own Block is still
held — a bare-id read never needed a reachability check at all, and neither does this. `"sealed"`
and `"pending"`/`"unclaimed"` cannot both hold for the same patch; `"queued"` and the other three
cannot either, under ordinary operation, since a queued patch has no written object yet at all.
`"queued"` and `"sealed"` can briefly overlap across the window between sealing a block and
clearing the queue afterward — `show` resolves this by looking for a real object before ever
falling back to the queue, so `"sealed"` wins.

A pending patch's own node-addressed operations (`edit-text`, `replace-binary`, `change-perm`)
resolve a real path when a recognition claim naming it leads back, through as many further held
claims as it takes, to a real parent block this
repository already holds, sealed or received — folding every link's own patches in order onto that
real parent's state, the same way a sealed block's own patches fold onto its parent's. A claim's
own declared parent need not itself be sealed or received: it can instead be the prospective block
*another* held, unsealed claim recognizes, and that claim's own parent carries on from there, and
so on, the identical chain walk `extract --claim` uses. When the chain resolves the path, that
patch's own `"resolved_through_claim_id"` names the claim given on the command line (the chain's
own foot), never an earlier link in its own chain; a tool can look up that claim's own signature
outcome in `sync pending`'s own `sync-pending-v1` listing. A claim whose own MAINTAINER signature
is invalid is skipped outright, never used to choose a path — checked at every link the chain
walks through, not only the one named directly; a link whose own patches do not actually fold
against its own declared parent is skipped the same way, its own fold failure named as the reason
— in neither case does `show` itself refuse. **The path stays unresolved** when every claim naming
the patch fails: some link's declared parent is itself only
pending, part of a chain of claims that is not yet realized; some link names more than one parent,
with no mainline to pick; the chain needs to resolve a block that two or more held claims
recognize, with none or more than one of them signed by an adopted key (a shared-block collision);
or the chain loops back on itself (a cycle). `"unresolved_node_id"` carries a `"reason"` alongside
it in every such case, naming which applies, rather than guessing a path — and when more than one
claim fails for a different reason, the most specific one is reported, in this order: an invalid
signature, a fold failure, a shared-block collision, a cycle, a chain, then a merge (the first two
are about the failing claim's or link's own soundness; the collision and the cycle are specific,
nameable facts about the store's state; the last two name only where the walk stopped, with
nothing more specific to go on). A bare sealed patch id shown directly stays unresolved too, also
naming why: `show` does not search for the block that sealed a patch shown by its own id; `prikk
log` or `prikk tree` finds it. **An `"unclaimed"` patch is classified before any of this is even
attempted**: since no held claim names it, there is nothing to resolve a path
through at all, and its own operations are reported unresolved with that reason directly.

**`sync accept --format json`: `sync-accept-v1`.** One document says what the delivery did: the counts the text prints, the objects written and merged, the signatures carried and each one's outcome against this repository's keys, and the file `--claims-out` wrote. Every field is in [JSON output](json.md#sync-accept-v1). **A refusal is `refusal-v1` and carries no count.**

**`sync pending` and its own `--format json`: `sync-pending-v1`.** `sync pending` lists patches
this repository holds that are named by a held recognition claim and named by no held Block:
patch objects present, minus those any held
Block's own `patch_ids` names, intersected with those a held claim's own `patch_ids` names. A
patch sealed by a held Block is excluded whether or not any ref — local or received — still
reaches that Block: a rolled-back block, or one a `received remove` orphaned, still excludes its
own patches, since the Block object itself, not any ref pointing at it, is what this listing
subtracts. This is a listing-only membership: `sync seal` is unchanged, still sealing a claim's
patches into this repository's own history regardless of what this listing shows.
`--format json`'s one document, `sync-pending-v1`, adds the recognition claim(s) naming each pending patch; its fields, the order of `patches[]` and `claims[]`, and what each `signature.outcome` means are in [JSON output](json.md#sync-pending-v1). **The text form is the count line, one id per line, and, in a repository of format 12, a line `taken back here: N patch(es) …` where work was taken back and one `retired author key: …` line for each retired key with pending work.**
**Reading a point: `tree`.** `tree` lists the files present at a point — a ref, or a bare block id — with
each one's mode, exact size and whether it is text or binary, by the same classification `checkout
--patch-plan --format json` reports. It reads received refs. Without `--ref` it lists the current branch,
and an unpublished current branch lists nothing, exit `0`; an explicit absent ref refuses. `--prefix`
filters by whole path components, and a file is read only when it is listed. `--format json` is
`tree-listing-v1`. See [Reading a point](../guide/tree-and-cat.md).

**`sync accept` and the work it brings back (0.72.0, format 12).** When the artifact holds a claim that `prikk sync unaccept` took back, `sync accept` writes the *accepted* record **after the objects, also when no object is new**, and says so (`accepted again: N claim(s) … are pending again (nothing in this artifact was new: …)`; `accepted_again_claims` in `--format json`). **Before its first write** it reads the log of work taken back, and over an incomplete record at the end of it refuses and names `prikk doctor --repair-tails`; over a log that is damaged or missing it refuses and names `prikk doctor --unaccept-all --plan-only`. **It still never adopts a key, a transition or a retirement from an artifact.**

**`sync unaccept <patch-id>... [--format json]` (0.72.0, format 12) takes accepted, unsealed work back: exactly the patches named, or nothing.** The ids given, together, must be all the patches of every claim that holds any of them, and of every pending claim that builds on those; otherwise it **refuses (`unaccept-incomplete`, exit 1), names what is missing and why** (*it is in the same claim*, *in another claim that holds a patch you named*, *in a pending claim that builds on work you named*), **and prints the whole command that works**, which does when run as printed. An id that was taken back before counts as named and changes nothing; if every id is of that kind it prints `taken back: 0 patch(es) in 0 claim(s)` and exits `0`. A patch that a sealed block names is refused (`unaccept-sealed`; the sentence names the branches and `prikk rollback-draft`), and any other id is refused (`unaccept-not-accepted`) naming `prikk sync pending`. The work is recorded in one log (`.prikk/unaccepted.container`), one record for the whole command (at most 65,536 claims; a command that names more refuses before it writes), so a stop leaves all of it or none of it. **It says** what was taken back; that the patches, blobs and claims **stay on this disk** (`verify` calls them unreached, as after `uncommit`) and that an archive made before still holds them; and that the same work comes back when you accept an artifact that carries it (`sync accept`: the same one, or a later one from the same branch, which carries the earlier work it builds on), **so keep the artifact if you may want it, and to keep the work away do not accept from that branch and look at `sync pending` before you seal.** Who learns of it: `sync pending` (the patches leave its list and one last line, `taken back here: N patch(es) …`, says how many are held and no longer accepted; `taken_back_patches` in JSON), `sync seal --claim` (refuses a claim taken back, naming accepting again), `verify` (the patches are unreached), `archive export` (leaves out the patches, the blobs and the claims, and counts the claims: `left out: N claim(s) of work taken back`), and `show` (*no longer accepted here*). `archive import` never brings a claim back: a claim the log does not know is pending, and a claim taken back stays so. `--format json` is `sync-unaccept-v1` ([JSON output](json.md#sync-unaccept-v1)); a refusal is `refusal-v1`. **A repository below format 12** refuses it, naming `prikk format upgrade --to 12`.

**`doctor --unaccept-all [--plan-only]` (0.72.0, format 12) is the way out of a log of work taken back that is missing or damaged inside** (a log that is **missing** at format 12 is damage, never *nothing was taken back*). Every command that must know what was taken back (`sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept`, `archive export`) refuses over it, naming this command; `verify` runs every other stage, names the log and exits `1`; `show` goes on and says it is not known whether an accepted patch is still accepted; `commit`, `seal`, `log` and `bundle` do not read the log. `--plan-only` lists the claims and patches and writes nothing. The run **sets the damaged file aside (kept, and named)** and writes a new log in one replacement that takes back **every** held claim that names a patch no block holds (one such patch is enough), and says what that costs: *accepted work that you still wanted is no longer pending either. Accept an artifact that carries it again to have it back.* Over a log that is sound it refuses and names `prikk sync unaccept`; **over an incomplete record at the end of the log it refuses and names `prikk doctor --repair-tails`** (the way out of that state: it removes the incomplete bytes, saving them first, and loses nothing that was taken back); below format 12 there is no log and it says so. `--format json` is not taken.

**Reading a point: `cat`.** `cat` writes one file's bytes at a point, text or binary, to stdout or to
`--output`. The content is resolved in full before anything is written, so a refusal writes nothing.
`--max-bytes` bounds what is written — exactly, and all or nothing — but **not memory**, which is the shared
replay's own cost; `--output` refuses an existing file without `--force` and any path inside `.prikk/`,
and is written to a temporary sibling then renamed into place. **Binary content refuses a terminal**, naming
`--output`; text is written. A path that is not a file at the point refuses with `path <p> does not exist at
<point>`. `--format json` is `path-content-v1`: the same fields as one `tree-listing-v1` entry, and no bytes.

**Writing a point into a new folder: `extract`.** `extract [--ref <ref|block-id>] <dir>` writes every file
at a point into a new directory that does not exist yet (without `--ref` and `--claim`, the tip of the current branch), no repository history and no worktree state, the
same shape `git archive | tar -x` produces. `<dir>` must resolve outside this repository's own root
(`.prikk/` included) — compared by identity, never by spelling, so a relative path, a `..` that lands back
inside, a symlinked parent, or a differently-cased or short-name spelling of the root on Windows all refuse
just as a plain path inside the worktree does; a path outside the repository, including a sibling
directory whose name merely starts with the repository's own name, is unaffected. The reason is the same
one `commit --from-worktree` already gives for its own worktree content: a copy left inside the repository
would be picked up as worktree content by the very next commit. Unlike `cat`/`tree`, **it anchors only
where a writer would**:
the same admitted-anchor rule `checkout`'s own worktree writes use, never the weaker rule that lets `cat`
and `tree` display any snapshot that merely decodes correctly. A `remotes/...` ref under a key this
repository has not adopted therefore always replays fully from its own genesis; past 63 blocks with no
admitted snapshot in reach, `extract` refuses by name, giving the distance, `--allow-full-replay` to
read it anyway, and `prikk verify` once so this repository records the history it confirms. Every file whose content has not changed since the admitted anchor streams straight from
its stored blob id, nothing is held resident past the one file's own size, and a path renamed after the
anchor still streams from that same id, at its new path. The target must not already exist; a leftover
`<dir>.prikk-extract-tmp` from an interrupted run refuses by name rather than being reused or deleted; the
whole write is atomic (a temporary sibling, then one no-replace rename), and every file and directory is
synced before it, so a crash never leaves a target with missing or partial content. `provisional: yes|no`
says whether an admitted anchor was actually found and used, or the replay fell back to genesis instead.

**`--plan-only`** reports the point's own file count, total bytes, `largest file: N bytes` and
`provisional`, and writes nothing at all — no target, no temporary sibling. **`--max-bytes N`/`--max-files
N`** refuse the whole point, by name, before the first byte is written — learning the point's own total
size this way costs what it costs (each file not already resident is read once to measure it), the same
cost a real write already pays; the *pre-walk's* own bound (refusing a point whose nearest admitted
snapshot is unreachably far back) is the separate, cheap guard against unbounded history depth, checked
before a single Patch or Blob is read, never relaxed by these flags. **`--format json`** (`extract-report-v1`) carries `extract_repository` (the repository's `.prikk`), `file_count`, `total_bytes`, `largest_file_bytes` (the single
largest entry's own byte length, always present, the same number the text form's `largest file: N bytes`
line gives), `provisional`, `written` (whether this call actually wrote the target), `point` (the ref name or
the block/claim id given, the one fixed key `tree`'s own `tree-listing-v1`/`cat`'s own `path-content-v1`
both use), `point_kind` (`"ref"`, `"block"`, or `"claim"`), `target_block_id`, `claim_parent_block_id`
(always present; `null` unless `point_kind` is `"claim"`, in which case it is the *named* claim's own
declared parent — the block its own patches would be sealed *onto*, not `target_block_id`, which is the
block the claim *recognizes*), `chain`, and `chain_signature` (both described below) — the same
hand-rolled, `schema_version`-named convention those commands already use. **`--claim <claim-id>`**
(mutually exclusive with `--ref`) previews a pending `RecognitionClaim` — the same id `sync seal --claim`
takes — as if its own patches were sealed onto its own declared parent, without sealing anything: useful
to inspect what a claim would produce (its size, or its content) before deciding to accept it.

When the named claim's own declared parent is not itself a real, reachable block, `extract --claim` walks
back through whichever other held claim, if any, recognizes that parent block, and so on, until it reaches
a block that genuinely is reachable from some branch or received history this repository holds — or until
the walk cannot continue at all, which refuses `claim-parent-not-sealed` exactly as a parent this
repository has simply never received does. Every link the walk visits is checked the same way: a claim
naming more than one parent (one built from an ancestor `Merge` block) is refused by name, at any position
in the chain, not only the one given on the command line — there is no field in any claim saying which
parent is mainline, so this is refused rather than guessed. When two or more held claims recognize the
same block the walk needs to resolve, the one signed by a key this repository has adopted is used, and
every other candidate is named in the report rather than silently dropped; with none, or with more than
one, signed that way, the command refuses rather than guessing which is true. A chain that would revisit a
block it has already visited refuses as a cycle. Every link's own MAINTAINER signature is checked: one
that fails to verify against an adopted key, or that carries no MAINTAINER signature at all, refuses the
whole command — the claim named directly on the command line is checked exactly the same way as every
other link; a signature that simply names a key this repository has not adopted is not treated as a
failure and does not by itself refuse. A link whose own patches do not actually apply onto the state
before it refuses by name, distinctly from a damaged repository. `--claim` takes the identical pre-walk
bound as `--ref`/a bare block id, extended to the whole chain: the trusted distance from the real block the
walk finally reaches, plus every additional unsealed claim the walk had to pass through to reach it
together, must not exceed the usual bound, or the command refuses by name — naming both numbers — unless
`--allow-full-replay` is given. `extract`'s own peak memory,
whole command, tracks the largest single file it actually reads (roughly twice that file's own size, not
once — see [Current State](current-state.md)), not the point's own total content size; this holds the
same way whether the point is named by `--ref`, a bare block id, or `--claim` — `--claim`'s own own
derivation step (`prepare_extract_plan_for_claim`) costs a little more than the ref/block-id path's own
equivalent planning step (about 1.1–1.3x, measured), but that planning cost is small next to the one
shared, dominant cost every path pays: streaming the point's own largest file once. See
[Current State](current-state.md) for the measured figures. See [Reading a point](../guide/tree-and-cat.md).

**`chain` and `chain_signature`: the whole walked chain, for a claim.** `chain` is `[]` for a ref or
bare block id, which name no claim at all; for a claim, it carries every link the walk actually
used, oldest first, the *named* claim always last. Each entry is `{"claim_id", "target_block_id",
"parent_block_ids", "signature", "other_candidates"}` — the identical field names `sync pending`'s
own `claims[]` entries already use for the first four, with `signature` the identical
`{"outcome": "sound"|"unverifiable", "key_id"}` shape too (an `"invalid"` link anywhere in the
chain always refuses the whole command first, so one never appears here). `other_candidates` is
non-empty only on the one link chosen because it was the single adopted-key candidate among two or
more held claims recognizing that same block; each entry there is `{"claim_id", "signature"}` for a
candidate that was named but not used. `chain_signature` is the single weakest `"outcome"` across
every link in `chain` (`"sound"` only if every link is, otherwise `"unverifiable"`; `null` when
`chain` is empty) — a consuming tool does not need to scan the array itself to tell whether the
whole chain traces back to an adopted key. The text form prints the identical information: one
`link N: claim <id> (<outcome>)` line per entry, root to foot, an indented line naming any
`other_candidates`, and an explicit `unverified` line whenever `chain_signature` is
`"unverifiable"`.

**`refusal-v1`: a machine-readable refusal document.** Under `--format json`, *every* refusal `extract`
exits `1` for — never a usage error, exit `2`, which prints no document — writes exactly one JSON document
to **stdout** (never stderr; stderr's own text and the exit code are entirely unchanged by this). This is a
structural guarantee at `extract`'s own command boundary, not merely a property each refusal happens to
have today: a refusal reached by a path this document's own list does not name still gets a document,
classified by a fallback, rather than exiting `1` under `--format json` with nothing on stdout.

```json
{"schema_version": "refusal-v1", "command": "extract", "refusal": "<id>", "reason": "<id>|null", "message": "<the stderr text>", "details": null}
```

**The contract for every JSON document, field by field, is [JSON output](json.md).** `details` is the last field, always written: an object for an id that defines one (always an object, never `null`), `null` for every other id, so a reader that ignores it reads
the same document it read before. It is built from values the command held when it refused, never from the sentence. The objects
are listed after the ids of every command, below.

`cat --format json` prints the same document with `"command": "cat"` and a subset of these ids plus `path-not-found`
(see [Tree and cat](../guide/tree-and-cat.md)). For `extract`, `refusal` is one of these stable, kebab-case ids or one every command shares (below): `over-max-bytes`, `over-max-files`,
`destination-exists`, `destination-inside-repository`, `temporary-sibling-exists`, `point-not-found`,
`claim-not-found`, `not-a-claim`, `claim-has-several-parents`, `claim-parent-not-sealed`,
`claim-signature-invalid`, `claim-does-not-fold`, `claim-chain-shared-block`, `claim-chain-cycle`,
`case-collision`, `no-checkpoint-in-reach`, `not-a-repository`, `outside-version-rule`,
`damaged-repository`, `io-failure`, `unsupported-repository-format`.
`claim-parent-not-sealed` means some link's own declared parent is neither itself reachable from any
branch or received history this repository holds, nor recognized by any other held claim — seal or
receive it first, then extract the claim again; this repository is not damaged.
`claim-signature-invalid` means some link's own MAINTAINER signature failed to verify against a key
this repository has adopted, or the link carries no MAINTAINER signature at all — the claim named
directly on the command line is checked exactly the same way as every other link in the chain the
walk builds from it. `claim-does-not-fold` means some link's own patches do not actually apply onto
the state the chain has built up to that point — that claim is unsound, not this repository. A
link whose own patch names a path outside this version's own rule (today: a decode-table character) is not this
case: it reads `outside-version-rule`, with the same "outside what this version of `prikk` accepts"
sentence `extract --ref` gives for the identical path (see "A path this version of `prikk`
does not accept is not damage", above) — a claim can be perfectly sound and still carry a patch a
newer `prikk` wrote.
`outside-version-rule` itself means the refusal's own cause was a path this version of `prikk`'s own
rule refuses (today: a decode-table character), never corruption — decided from the error's kind, never from its
message text, and given both by `extract --ref`
(a point whose own history replays a patch naming such a path) and by `extract --claim` (a chain
link whose own patch names one) for the identical underlying cause. An empty, absolute, too-long,
or otherwise ill-formed path is a different cause, invalid by prikk's path rule itself rather than by this version's, and reads `damaged-repository`, never this id.
`claim-chain-shared-block` means two or more held claims recognize the same block the walk needed to
resolve, with none, or more than one, signed by a key this repository has adopted — picking one
without that would be a guess. `claim-chain-cycle` means the walk would have revisited a block it
had already visited earlier in the same chain. `reason` is set only for `no-checkpoint-in-reach`,
naming which of three conditions the admitted-anchor search found in reach — **one cause at a
time**: the first blocker the search meets, not necessarily the only one. Fix it and run again; the
next refusal names the next cause, if any. In priority order: `signer-not-adopted` (a recorded
checkpoint whose signer this repository has not adopted — adopt the key), `not-recorded` (a
checkpoint in reach, never recorded by `verify`/`seal` — run `verify`), or `no-checkpoint` (none at
all — `--allow-full-replay`). Every other id carries `reason: null`. `message` is stderr's own text,
without its leading `error: ` prefix — the generic framing applied to every command's own error,
never part of the refusal's own text itself; the JSON document never paraphrases it.

**This is this project's own form for a JSON refusal**, the same for every command: `refusal-v1`'s shape is
`schema_version`, `command`, `refusal`, `reason`, `message` and `details` (next paragraph).

**Every command with a JSON form prints `refusal-v1` for a refusal.** Under `--format json`, a refusal (exit `1`; never a
usage error, exit `2`, which prints nothing on stdout) of `init`, `status`, `worktree-status`, `log`, `show`, `diff`, `tree`, `cat`, `checkout
--patch-plan`, `extract`, `branch`, `tag`, `key status`, `format show`, `merge-plan`, `sync pending`, `sync accept`, `sync unaccept`, `verify`, `doctor`, `trust maintainer list|add|check`, `trust author list`,
`trust apply`, `trust import`, `archive export|import|verify` and `bundle import|preview|verify` writes exactly one `refusal-v1` document to stdout, with the command's name in
`command` (`trust-maintainer-add`, `archive-verify`, `bundle-preview`, …); stderr's text, which `message` repeats, and the exit code are
what they were. It is printed from one place and **only when nothing else was written to stdout**, so a report that exits `1`
(`verify` with findings, `worktree-status` on a dirty tree, `trust maintainer check` of an id that is not adopted) is never followed
by a second document. The ids added for these commands: `not-a-repository` (the directory holds no `.prikk`), `point-not-found` (a ref
or block id the command was given names nothing), `not-an-ancestor` (`log --after` of a block the ref's listing does not contain), `damaged-repository`, `io-failure`, `unsupported-repository-format` (the marker holds a number this prikk does not read), `object-not-found` (`show` of an id the store does not hold),
`lock-conflict` (another command is publishing; wait and run it again), `interrupted-publication` (a publication stopped before it
finished; the message names `prikk ref complete` or `prikk unlock`), `input-not-found` (the named bundle or archive file is not
there) and `input-undecodable` (it is there, and is not a valid artifact), plus `destination-exists` for `archive export`.
**`refused` is the fallback for any refusal no raise site classified**; a release that classifies one names the new id in its
`### Output changes`. An id is decided from the error's kind, never from its message.

**`details`, per id.** `null` for every id not named here (`json.md` has the same table). An id's object has the same keys whichever command prints it.

| id | `details` | when |
|---|---|---|
| `claim-not-found`, `not-a-claim`, `claim-has-several-parents` | `{"claim_id"}`: the claim `--claim` named | always |
| `claim-parent-not-sealed` | `{"claim_id", "claim_parent_block_id"}`: the claim, and the parent block it declares that this repository does not hold | always |
| `claim-signature-invalid`, `claim-does-not-fold` | `{"claim_id"}`: the link whose signature failed or whose patches did not apply (not always the claim named) | always |
| `claim-chain-shared-block` | `{"target_block_id", "candidates": [{"claim_id", "signature": {"outcome", "key_id"}}]}`: the block several claims recognize, and each of them | always |
| `claim-chain-cycle` | `{"claim_ids": [...]}`: the claims the walk found in the loop, in walk order, the claim that closes it named again at the end | always |
| `lock-conflict` | `{"holder_pid"}`: the pid the holder recorded in its lock. For a person to read, never to decide on: it can name another process in another pid namespace, or one that is gone | the object is always there; `holder_pid` only when the lock judge read a pid (never with `PRIKK_LOCK_WAIT_SECONDS=0`, which refuses without reading the lock) |
| `interrupted-publication` | `{"ref_name"}`: the ref whose publication stopped | the object is always there; `ref_name` only when the state names a ref (not for a damaged pointer index or a legacy timestamp, which give `{}`) |
| `unaccept-incomplete` | `{"named": ["<patch id>"], "missing": [{"patch_id", "why", "claim_id"}], "command": "prikk sync unaccept <ids>"}`: what was given and counted, each patch needed besides with its `why` (`same-claim`, `another-claim` or `builds-on`) and the claim that makes it needed, and the whole command that works as printed | always |
| `unaccept-sealed` | `{"patches": [{"patch_id", "branches": ["heads/main"]}]}`: each sealed patch given, and the local branches whose history holds it | always |
| `unaccept-not-accepted` | `{"patch_ids": ["<id>"]}`: the ids given that are no accepted, unsealed patch here | always |
| `over-max-bytes` | `cat`: `{"size", "max_bytes"}`, `size` being the file's byte count (the `size` of `tree` and `show`); `extract`: `{"total_bytes", "max_bytes"}`, `total_bytes` being the point's content bytes (the `total_bytes` of `extract --format json`) | always |

`claim_parent_block_id` is the name `extract --format json` already gives the claim's declared parent. `target_block_id`, `claim_id`
and the `signature` object are the names a `chain[]` entry of the same report uses.

**Trusting a key: `trust maintainer add`, and a key id that is already bound.** `trust maintainer add
--key-id ID --public-key HEX` adopts one MAINTAINER key. A key id stays bound to the first public key it
was adopted with — **also after `trust maintainer remove`**, because the id travels in every signature and
a changed key under a familiar id is what trust on first use exists to catch — so offering a *different*
key for such an id refuses (exit `1`, `error: precondition not met: …`, nothing written). The message
says which state the id is in: *already adopted* (it is in `trust maintainer list`), or *not currently
adopted, but bound to the key it was first adopted with* (it was removed). Re-adding a removed id with its
**original** key works, unless that key was retired under another id. Either way the way forward for a different key is a distinct id: its maintainer
signs under one (a key made by `prikk key generate --out <path>` has one) and you adopt it with
`trust maintainer add --key-id <that id> --public-key <its public key>`.

**A public key is adopted under one key id, ever (0.68.0).** `trust maintainer add`, `trust maintainer rotate` (to `--from`'s own key too) and `trust apply` refuse a public key the
trust record has bound to another id, **whether that id is adopted, retired or removed now**, naming the id that holds it, with the `refusal-v1` id **`maintainer-key-bound-to-another-id`**
and nothing written. The sentence carries the way out for each case: *adopted* — nothing to adopt, the key signs as that id (a rotation to the key's own id needs a new key: `prikk key generate
--out <path> --role maintainer`, or on Windows `prikk key generate`, then the same `rotate` with it); *retired* — a retired key is not adopted again, so a new key made by `key generate` is adopted under its own id; *removed* — add it back
as the id that held it (`add --key-id <that id> --public-key <hex>`), and what that id signed verifies again. **A retired key is not adopted again, with no exception:** where a repository holds one key under two ids already, the removed one is not
added back once the other is retired, by `add`, `rotate --to` or `trust apply`, and a rotation does not hand the key it retires to it; `remove` says so instead of offering the `add`. For `trust apply` the person who can
act is the statement's signer: the sentence says a new statement is needed, and what it must say.

**Two cases are refused before anything is written, because they mislead; every other key id is accepted.** A key id is a name: `legacy-maintainer`, `author`, `maintainer` and any label that is not of the next shape claim nothing, and stay accepted.
- **A key id of the shape prikk derives** (`ed25519-` and 16 lowercase hex digits) **that is not this key's own** (``error: precondition not met: key id <id> has the shape of a fingerprint (`ed25519-` and 16 hex digits) but is not this key's own id; adopt it as `--key-id <its own id>` (`prikk key public` prints it), or use a label that does not start with `ed25519-` (`legacy-maintainer`, `author` and `maintainer` are accepted)``, exit 1, `refusal-v1` id **`maintainer-key-id-not-the-keys`**). A reader takes that shape for a fingerprint; signing already refuses a key-id file that holds such an id. **`setup` applies the same check** to `PRIKK_MAINTAINER_KEY_ID`, before it creates anything.
- **A public key that can verify nothing** (not a valid Ed25519 point, or a small-order key such as the all-zero one: strict verification rejects every signature under it): `refusal-v1` id **`maintainer-public-key-unusable`**, the message naming that `prikk key public` prints the key to adopt. The library decides it (`prikk-crypto`), not a list of bad keys here.

**Reading still accepts them.** A repository that already binds such an id or key (an earlier prikk adopted it) keeps verifying. `trust maintainer list` marks the binding: a `note:` line under it, in words that say what is wrong and do not call the repository damaged, and `keys[].defect` (`id-looks-derived-but-is-not-the-keys` or `public-key-cannot-verify`, else `null`) with `defect_message` in `trust-list-v1`.

**A key already under two ids (0.68.0).** A repository made by 0.67.0 or earlier, or a trust record imported from one, can hold one public key under two ids (above: new ones are refused). **Nothing about such a repository is refused**, and `verify` reads it as it did. What changes is that the commands say so. A key adopted as more than one id is marked on each of its rows by `trust maintainer list` (`note: this public key is also adopted as <id>`; `keys[].also_adopted_as` in `trust-list-v1`, the other ids in adoption order, `[]` for a key under one id; the rows and their order are unchanged). `retire`, `rotate --from` and `remove`, and each one's `--plan-only`, say **the key stays adopted as the other id, and still seals, and what it signs there counts**, and name what stops it: `prikk trust maintainer retire --key-id <other>` (what it signed so far keeps verifying), or `remove --key-id <other>` (what it signed stops verifying; `--plan-only` first shows what); where the other id holds the only adopted key left, `retire` and `remove` refuse the last key, so the words name `prikk key generate --out <path> --role maintainer` (on Windows `prikk key generate`) and `prikk trust maintainer rotate --from <other> --to <its id> --public-key <its public key>`. **`remove`'s result line says what stops, not everything:** what was signed under the removed id stops verifying (measured: a block it sealed does, a block the other id sealed does not), and where the plan found nothing signed under it, the line says *nothing stops verifying*, as the plan does. `doctor` names **only the harmful state**, an id that was retired or removed whose key is still adopted as another (`PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED`, a warning, exit unchanged): its retirement or removal does not stop the key. A key under two ids that are both adopted harms nothing and gets no `doctor` line.

**In a format-9 to 12 repository the change is a chain record (from format 10 the chain's anchor follows).** `trust maintainer add` and `remove` append **one unsigned transition** to `.prikk/trust/transitions.container` (RFC 172 §3A) with the same arguments, exit codes and output, **and never read a seed**; the policy and key containers keep the root epoch and are not rewritten once a chain exists, and a repeat after a kill finds the change made and writes nothing. In a format-6, 7 or 8 repository they append a policy snapshot, and no chain exists. `prikk setup` writes the root epoch while there is no chain. Over a chain with a torn tail they refuse naming `prikk doctor --repair-tails`; over a damaged chain, naming the sound-copy sequence; either way, writing nothing.

**`trust maintainer retire` and `rotate`, in a format-9 to 12 repository.** `retire --key-id K` ends K's authority **from a point**: with no `--at` the point is every local ref's current tip (heads and tags), **so nothing already in the repository stops verifying**; `--at <ref>=<block>` (repeatable) counts from an earlier block of that ref instead, and then **work K signed after it stays in that ref's history and stops verifying for good** (nothing re-signs history; `verify` and the refusals name the way on **in place**, from the point, and **no sentence advises copying the old tip's files**, because a thief's change made in a stopped block would come along: the walk is [Troubleshooting](../guide/troubleshooting.md#moving-a-retired-keys-point-earlier-needs-repository-format-11-and-the-other-refusals-of-a-retired-keys-point-0690)'s). A block that was never the tip of its ref is refused, naming `prikk log --ref`. `--reason TEXT` (1 to 1,024 bytes, no control character) is recorded and shown. `rotate --from K1 --to K2 --public-key HEX` is one record: K1 retired, K2 adopted, K2 checked as `add` checks a key. **Both write one unsigned record, never read a seed, and refuse in a format-6, 7 or 8 repository naming `prikk format upgrade`.** **`retire --key-id K --at <ref>=<block>` of a key that is retired already (0.69.0, format 11) moves K's point earlier**: it writes one unsigned record (tag 5) that every point already recorded must reach (a reader counts a block of K only if all of them reach it: **a point can only go earlier, never later**). The new point must be within every present point and name only refs a present point names (`cannot move K's point to the place --at names: it is not before the point K has now`); a point equal to the present one is `nothing to do: K's point is already where --at names it` (exit `0`, nothing written); `--plan-only` is checked the same way and prints, beside the other keys' blocks after the point (`<n> block(s) on <ref> (J: 1)`), the way on in place. **A retired key's `retire` without `--at`** is refused, naming `--at` (and `--to 11` where the repository is at format 10), unless that retirement is still the trust tip: then it is the repeat after a kill, writes nothing and exits `0`. **At format 9 or 10** the move is refused before anything is written, naming `prikk format upgrade --to 11` and what a prikk older than 0.69.0 then says (`unsupported format version: 11`). **`trust statement move-earlier`** makes the statement `trust apply` accepts for it (a `retire` statement of an already retired key is refused, naming it); `trust import` of a record that holds a tag-5 record into a format 9 or 10 repository is refused before any write, naming the same command. A key that is not adopted, a retired key adopted again, and the last adopted key are refused; a repeat after a kill finds the record at the trust tip and writes nothing. **`--plan-only`** (on `retire` and on `remove`) prints by object kind what would stop verifying and every ref that holds it, and writes nothing; at the default point it says nothing would stop. **A key that is not adopted:** `remove` asks that the key's signatures never count, and exits `0` exactly when that already holds. **A key that was removed or never adopted:** `remove --plan-only` prints `nothing to plan: <how it left>` and `remove` prints `nothing to do: <how it left>` (the same words, `K is not adopted any more (it was removed)` or `K is not an adopted key`), both exit `0`. **A retired key** is refused by both, with exit `1` and one sentence (`cannot remove K: K was retired by transition N; what it signed before its point still counts, and remove cannot change a retired key`), and nothing changes. `retire` and `rotate` of a key that is not adopted are refused with exit `1`. Each reads the trust set once, so the answer is the same whether the key left before the command started or while it ran. The rules (what counts, the rollback rule, received history) are in [Trust Threat Model](trust-threat-model.md#retiring-and-rotating-a-key-formats-9-to-12).

**`trust statement` and `trust apply` (format 9 to 12).** `trust statement add|remove|retire|rotate|move-earlier … --trust-tip HASH --in-history BLOCK --out FILE` signs one trust change with the local maintainer seed (as `seal` finds it) and **opens no repository**: the trust tip and the block are copied from `trust maintainer list`'s `for a statement:` line, and a retire, rotate or move-earlier takes its point as `--at <ref>=<block>:<ref-state>` (repeatable; copied from `trust maintainer retire --plan-only`'s `for a statement:` line). **`--in-history` is required** (exit 2 without it, as are `--trust-tip`, `--out` and a retire's, rotate's or move-earlier's `--at`); the file is never written over another. It prints the action, the signer, the trust tip and **the coverage sentence**: *applies where the trust record is this one and a local branch or tag holds block B: this repository and its copies*. `trust apply FILE [--format json]` **reads no seed** and checks, before any write: format 9 or later, that the file decodes, that its signer is adopted now (not removed, not retired) and its signature verifies, that its trust tip is this repository's, that a local branch or tag holds its block, and that the action is valid now; then it appends one signed record and prints the transitions under the tip, the adopted keys at it and now, and the trust tip before and after. **A repeat after a kill writes nothing and exits 0.** `--format json` prints `trust-apply-v1`; a refusal is `refusal-v1` with the ids `chain-needs-upgrade`, `input-undecodable`, `statement-signer-not-adopted`, `statement-signature-invalid`, `statement-trust-tip-mismatch`, `block-not-in-history` and `statement-action-invalid` (see [JSON](json.md)). What a statement covers and what it does not stop: [Trust Threat Model](trust-threat-model.md#statements-a-trust-change-signed-beforehand).

**`trust export` and `trust import`.** `trust export FILE` writes the repository's whole trust record (the root epoch's policy, every key it binds, the chain's records, byte for byte) to a **new** file, never over one; it reads no seed and opens the repository for reading, takes no lock, and reads the policy, the keys and the chain once: **the file is the one state it read**, whether or not a trust change lands beside it. It refuses a repository that never adopted a key (`no-trust-record`) and one whose trust containers have a torn tail (naming `prikk doctor --repair-tails`). `trust import FILE [--format json]` gives it to a repository **with no trust record** (made by `init`, before any `trust maintainer add`), so the stage answers every trust question as the source does, **trust tip included**; it checks everything before the first write (the stage has no record, or holds a prefix of this file's; the file decodes; the chain derives), refuses a chain in a format-6, 7 or 8 stage (`chain-needs-upgrade`), and **a repeat after a kill completes an import this file started** (the import writes a journal, `.prikk/trust/import.journal`, naming the file, before its first write and removes it after its last: a repository that holds a record and has no journal of this file's is `trust-record-exists`, a prefix of the file's record included, except one that holds exactly this record, where the repeat writes nothing and exits `0`, `"imported": false`); a different file over a partial import is `trust-record-exists` too, and that refusal names the two ways on: `prikk trust import` of the file the journal names, or a new stage by `prikk init`; `prikk doctor` reports a left-over journal the same way (`PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`). It prints each key (`adopted`, `removed` or `retired`), the transitions and the trust tip; `--format json` prints `trust-import-v1`. **A deliberate adoption: nothing else adopts from the file**, and the file carries no history and no seed (see [Trust Threat Model](trust-threat-model.md#giving-a-fresh-stage-the-live-repositorys-trust)).

**`trust maintainer list`, in a format-9 to 12 repository, shows the chain**: after the adopted keys, `trust chain, N transition(s), oldest first:` and one line per record, `<seq>. <action> <key id>  unsigned`, `signed by <id>`, or `signed by <id> (block <block>, trust tip <hash>)` where a statement made it (with no transition, one line: `trust chain: no transitions yet`); then **`trust tip: <hash>`** (the hash of the last record, or of the root epoch while there is no chain, so every repository has one), and **`for a statement: --trust-tip <hash> --in-history <tip block>`**, the block being the tip of the current branch. A repository with no block prints `--trust-tip` and says a statement cannot be made there yet (a statement names a block a local branch holds). **The list answers whatever the current branch is:** a **closed** current branch is read as every reader reads it, and the line names its tip (a statement made from it applies, since a closed branch is a local branch that holds the block). Where that branch has no block yet or cannot be read (damaged refs: `verify` and `doctor` report them), or `.prikk/current-branch` is empty, unusable or names a branch that does not exist, the keys, the chain and the trust tip print as always, `for a statement:` says no statement can be made there and why (with the way out the other commands name), and `in_history` is `null`; no other branch's block is offered in its place. **It reads no seed.** A format-6, 7 or 8 repository's list has no chain lines. `--format json` carries, always present, **`trust_tip`**, **`chain[]`** (empty with no chain; each `{seq, action, key_id, to, public_key, point, reason, signed_by, statement}`, with `null` where an action has no such field) and **`for_a_statement`** (`{trust_tip, in_history}`, `in_history` `null` when there is no block, when the current branch gives none, and in format 6, 7 and 8); see the `trust-list-v1` rows of [JSON](json.md). **A damaged chain refuses the list** (it fails closed like every reader of the adopted set).

**`trust author list [--format json]` (0.70.0)** lists every AUTHOR key id this repository has recorded, with its public key: **keys recorded on first sight, bound to their id for this repository, and conferring no authority** (the text says so in its first line). A key is recorded by the authoring path, or by a `sync accept`, `bundle import` or `archive import` that carried it, and is checked against nothing; the list is for comparing: `prikk key public --role author` on the author's machine prints the key it should match, all 64 digits. The same key is printed beside a patch's key id in `show` (*`author <id> (sound), key <hex>`*; *`key not recorded here`* where none is), `status --format json`, `sync pending --format json` and `sync accept --format json` (`public_key`; the meaning of each `outcome` and `public_key` pair is one table in [JSON](json.md#the-author-key-a-patch-names)). **It adopts nothing, trusts nothing and writes nothing**, and takes no seed. One line per key, in key id order; an empty list says *no author keys are recorded here* and exits `0`, in every repository format. **An id with two different keys** (the legacy state of an installation before 0.45.0, which shared the id `author`) has both lines marked *two keys recorded for this id*, and one sentence after the list says to compare each with `prikk key public --role author`; `--format json` is `trust-author-list-v1`, **one entry per id** with `public_keys`, an array, so a reader that keys the list by id loses nothing. **A container with a damaged entry refuses the list** (exit `1`, the container's own sentence; `prikk verify` fails over the same damage and names the same ways out), as a patch's `author` then reads `unreadable`: the same reader answers both. A trailing partial tail does not refuse it: the entries before it are whole. `prikk trust author <anything but list>` is a usage error (exit `2`).

**`trust author retire --key-id ID [--reason TEXT] [--plan-only]` (0.72.0, format 12: `prikk format upgrade --to 12`)** retires one AUTHOR key **in this repository** and writes one record of the trust chain (the id, its role, the point as `trust maintainer retire` takes it, the reason). It is for a machine that is lost or stolen: whoever holds the seed can still sign as that author, and `sound` could not tell them from you. **What changes:** a patch under the key that is **not** on a local branch (queued, pending from a `sync accept`, or received) reads `retired` where it read `sound` (`show`; `status --format json`, `sync accept --format json` and `sync pending --format json`, per patch; and **in the text of `sync accept` and `sync pending`, one more line, not indented, for each retired key that has work there**: ``retired author key: 2 of these patch(es) are under ed25519-…: `prikk sync pending --format json` names them, and `prikk sync unaccept <patch-id>...` takes them back``, where in `sync accept` *these* is what the artifact carried and is pending here, and nothing is printed when there is none; `status` text is unchanged; `invalid` and `unverifiable` stay); work already on one of your branches stays `sound`, whoever wrote it; **`commit` and `rollback-draft` refuse to sign with the key**, under the lock, before the first write (`author-key-retired`: the sentence prints the two files of the key by path and the route to a new key of the platform where it is printed: `prikk key generate --out <that folder>/author.seed` on Linux and macOS, and on Windows, where `--out` is refused, `prikk key generate` and where to save the seed and the key id it prints); `key status --role author` and `trust author list` say `retired`. **It is local**: your other machines, and anybody you sent work to, still call the key's work `sound` until they run it too; `verify` prints nothing for `retired`; there is no un-retire. No question and no `--yes`: the run prints what `--plan-only` prints (the counts, and what to do to keep a pending patch `sound`: seal it first), without the advice that is too late. An id that is already retired is *nothing to do*, exit 0; an id with no recorded AUTHOR key here, and a repository below format 12, are refused before any write (the second names `prikk format upgrade --to 12`).

**`verify` reports the chain only when it is not whole**: `PRIKK-TRUST-CHAIN-BROKEN` (a record that does not decode, does not link or cannot apply; **and a chain file that is missing, cut, or more than one record ahead of the witness `trust/witness.container` records after each append**) and `PRIKK-TRUST-TRANSITION-INVALID` (a signature that does not verify against the key adopted at that point, or a statement for another trust tip) are blocking, carry the `trust-chain` way out (`manual`: the sound-copy sequence; nothing repairs a chain automatically), and are one `doctor` error each. A whole chain prints nothing, and **an unsigned transition is never a warning**. A torn tail is `trailing partial trust chain bytes: N` and a warning, and `prikk doctor --repair-tails` truncates it (the trust chain is one of the files that repair covers, and the chain's witness another: `trailing partial trust witness bytes: N`). **`commit` and `rollback-draft --append-inverse` refuse over a chain that is not whole too**, in the sentence `seal` uses, queueing nothing; your files stay as they are. A torn tail stops neither.

`--format json` prints one document and nothing else. On success it is `trust-add-v1`:
`{"schema_version": "trust-add-v1", "key_id": "…", "public_key": "<lowercase hex>", "newly_added": true,
"adopted_count": N}`. `newly_added` is `false` only for the idempotent re-add of an id that is already
adopted with the same key; re-adding a *removed* id with its original key is `true`, because the adopted
set gained the id (the key's own record was already kept and is not rewritten). `adopted_count` is the
`adopted maintainer keys: N` line of the text form. On exactly the refusal above it prints a `refusal-v1`
document to stdout, with `"command": "trust-maintainer-add"`, `"reason": null`, and `refusal` one of two
stable ids: `maintainer-key-id-adopted-with-different-key` (the id is adopted now) or
`maintainer-key-id-bound-to-removed-key` (the id was removed and only its first key remains on record).
Every other failure prints `refusal-v1`, exit `1`: a malformed key id is `"refusal": "maintainer-key-id-malformed"` and a malformed public key
`"maintainer-public-key-malformed"` (the message names the argument), and a case-insensitive collision with another adopted id, a held
lock or a torn container tail has the shared ids (the collision is `"refused"`).

**Removing a received pointer: `received remove`.** `received remove <remotes/…> [--plan-only]`
removes one received ref's own pointer from the received-index container — the same container
`bundle import`/`archive import` write and `cat`/`tree`/`extract` read at a bare
`remotes/…` point (`checkout` refuses one, in every mode). **The objects it reached are not removed, only the pointer**: a stored `Block`,
`RefState`, `Patch` or `Blob` nothing else reaches any more is reported by `prikk verify` as an
**unreached object** (`unreached_objects`, with `object_type` one of `"block"`, `"ref-state"`,
`"patch"`, `"blob"` or `"tag"`) and by `prikk doctor` — never a failure (the fields are in [JSON output](json.md#verify-report-v1)). **A
`Patch`, a `Blob` or a `Tag` that nothing reaches is one count line, not a warning each** (content left behind, for example, by a commit taken back with
`prikk uncommit`, a received ref removed, a rolled-back block, discarded commits, or an import that was refused or interrupted
after its objects were written: nothing was published under it, so there is no trust question): `verify` prints `unreached content: N object(s) (P patch(es), B blob(s)) that nothing reaches -- …` (with `, T tag(s)` after the blobs where a tag is unreached) (no line at all when
there are none), `doctor` gives one `info` issue, `PRIKK-DOCTOR-UNREACHED-CONTENT`, and `verify --format json` is unchanged:
`unreached_objects` still lists **every** object with its `object_type`, so the detail moved to where a tool reads it. The `unreached
objects: N` line stays the total. A `Block` or a `RefState` keeps its per-object warning (`PRIKK-DOCTOR-UNREACHED-OBJECT` for
`doctor`), because its publication trust was not checked. Exit codes are unchanged. A rolled-back or
`received remove`d block's own patch (and the blobs its own operations name), a claimless accepted
patch, and a crashed or interrupted import's leftover patch and blob objects are counted too. An
object counts when no tip, no WAL record and no pending patch (with the blobs its operations name)
reaches it. A `Block`/`RefState`'s own publication trust is skipped while it stays
unreached (reclassified, and checked again, the moment something reaches it); a `Patch`/`Blob` has
no publication-trust concept to skip in the first place — for them this is purely a presence
record. The bytes stay either way; no command removes them (no reclamation exists, and none is scheduled). **A Block this version cannot read** (a path in its history is
outside what this version of `prikk` accepts, as an older prikk let an archive land) **and that nothing reaches is a warning too**: `verify` prints `warning: block <id>: state root not verified: …` and exits `0`, and `doctor` gives
`PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE`, so `received remove` of the ref that reached it is the way out.
While something reaches such a block it still fails `verify`; genuine damage (a state root that does not verify) in an unreached
block still fails. `archive export` of such a repository carries the block's patch, and `archive verify` and `archive import` accept
it as unreached (see "One case is held, not refused", above). When `verify` also reports a
damaged object, the walk cannot read past it: objects reached only through the damaged one are
counted as unreached, and their publication trust is not checked, so the count can include objects
that are in fact reached. `verify` still fails on the damage itself (`verify/reachability.rs`,
`verify/objects.rs`). `--plan-only`
reports what would be removed — the pointer's own current target — writing nothing (a name with no received pointer is
refused, with or without `--plan-only`: `no received pointer named remotes/heads/x -- nothing to remove`, exit `1`), but it still takes the container's lock for the duration of the read: the same
reason `compact`'s own `--plan-only` variants do — an operator acts on what a preview reports, and
the read should not go stale against a concurrent writer before it reaches the terminal; the lock
is released once the read is done. A real run saves the removal to the recovery log
unconditionally, naming the run id so `prikk doctor --recovery-restore <id>` can undo it, as long
as nothing has since written to the same slot (a later, sound re-import of the identical name makes
the restore refuse, rather than silently discarding it). Refuses a name that does not start with
`remotes/`, a name with no received pointer, and a damaged received index, the same way `compact
--received-index` already does.

**Comparing: `diff`.** `diff` shows what changed between two states. A bare `prikk diff` compares the current
branch's tip (with any queued commits) against the **worktree** — exactly what `commit` would author, so `commit`
then `diff` is empty again; `--from <point>` compares that point against the worktree; `--from` and `--to`
together compare two points, each a ref (a received ref is read, not adopted) or a bare block id. A lone `--to`
is a usage error. Each differing path has one status: `added`, `deleted`, `modified`, `renamed`, `mode` or
`binary`; a new worktree file is `added`, with its content, and ignored paths never appear. Text changes carry
unified hunks with 3 lines of context, and a last line without a newline is marked as `diff -u` marks it. A
rename is reported only when history (or a live `prikk mv`) **declares** one, never inferred from similar
content. A binary file shows ids and sizes and never its bytes; `prikk cat` reads either side. A worktree path
`commit` would refuse is named under `unsupported_paths` with `commit`'s own refusal and no content. The line
diff is shortest within a work bound, above which the entry says `minimal: false` and its hunks, still valid,
are larger. `--path` (repeatable, exact) filters the output, and the work is whole-tree either way. Two states
that are the same give `no differences` and exit `0`; `diff` writes nothing. An unsupported operation, or a
blob that is missing or does not recompute, in either history fails the whole call. `--format json` is
`diff-report-v1`; see [Comparing](../guide/diff.md).

## Size bounds on incoming artifacts

RFC 158 Stage A: `bundle import`, `bundle preview`, `bundle
verify`, `sync compare`, `sync build` and `sync accept` all read a file arriving from outside the
repository, and every one of them refuses **before reading it** when its size is over the bound —
on the open file's own metadata, so nothing large is allocated to discover it is large, then
enforced again while it streams, so a lying declared size is still caught. Every refusal names what
was too large and its size, the bound applied (in bytes and the nearest binary unit), where that
bound came from, and how to change it; none of them says "malformed" or a bundle is "persisted"
data, since neither is true of an oversized but otherwise well-formed input.

Each size bound and each count bound below is set by the variable named beside it, except the have-list's, which are fixed. The size bounds:

| bound | default | applies to | override |
|---|---|---|---|
| bundle | 256 MiB | `bundle import`/`preview`/`verify` | `PRIKK_BUNDLE_MAX_BYTES` |
| sync exchange artifact | 256 MiB | `sync accept` | `PRIKK_EXCHANGE_MAX_BYTES` |
| sync summary | 16 MiB | `sync compare` | `PRIKK_SYNC_SUMMARY_MAX_BYTES` |
| have-list | 64 MiB | `sync build --have` | fixed — no override exists |

A bundle and a sync exchange artifact also each declare a count of objects they carry (bundles) or
of patches/blobs/author keys/claims (exchange artifacts), bounded by `PRIKK_BUNDLE_MAX_OBJECTS` and
`PRIKK_EXCHANGE_MAX_OBJECTS` respectively (default 100,000 each), and the sync summary's ref count
by `PRIKK_SYNC_SUMMARY_MAX_REFS` (default 100,000). The have-list also has a fixed count bound, 100,000 patches, with no override.

**The per-object bound** applies to `bundle import`, `bundle preview`, `bundle verify` and `sync
accept` — everything that decodes objects from outside, never to a repository's own `commit`, which
is not bounded by default. It measures an object's *encoded* size as it travels — its content plus
a header — checked on the length prefix before the object's bytes are copied or decoded. **So a
file of exactly the bound you set refuses:** the header adds **69 bytes** (measured, for text and
binary files alike, and pinned by a test), so a file of N bytes needs a bound of at least N + 69.
The refusal names the size it saw, which is that N + 69. Default: 256 MiB, the same as the total
bundle/exchange bound, so it is inert at the defaults — it only acts once an operator lowers it.
Resolved highest-precedence first: `--max-object-bytes N` on the command itself (on `bundle import`,
`bundle preview`, `bundle verify`, and `sync accept`), else the repository's own
`incoming.max-object-bytes` in `prikk config` (not available to `bundle verify`, which opens no
repository), else the default. The bound is never taken from the input it bounds — nothing inside a
bundle or exchange artifact can raise it, and nothing an import or accept writes can reach
`.prikk/config`.

**All three bundle-reading commands stream a regular file** rather than buffering it whole
before the store sees a byte, but by different amounts, because each needs a different amount held
in memory while it works:

- **`bundle import`** stays an open file the store reads and re-reads in place, deciding and
  writing one object at a time; its own memory follows roughly the size of the largest single
  object the bundle carries, not the whole bundle (measured, one 100 MiB object: about three times
  the object's own size, 3.06).
- **`bundle verify`** decodes one object at a time and keeps nothing past its own turn, the same
  shape as `bundle import` — its own memory also follows roughly the largest single object, a
  little lower than `import`'s own figure since it never writes (measured, one 16 MiB object:
  about 2.3 times the object's own size).
- **`bundle preview`** reads an object by seeking to its own range too, and never keeps a decoded
  `Blob` past the one call that read it (a `Blob` is file content, not closure metadata, so
  holding every one read would rebuild the whole bundle in memory one blob at a time). What is
  left is the comparison's own real working set: for one object, that is the object itself
  (measured, one 16 MiB object: close to `import`/`verify`'s own figure on the identical bundle);
  for a bundle that creates many files at once, the comparison genuinely holds each file's own
  content once while it decides what changed, so its own peak still grows with how much a bundle
  changes, not with the bundle's own size on disk (a mixed 158 MiB bundle peaks around 162 MiB,
  where `import`/`verify` on the
  identical bundle peak under 15 MiB).

A pipe or FIFO input to any of the three is unchanged: a non-seekable input cannot be read twice,
so it is still read into memory whole before anything else happens.

**`prikk config`** is a repository's own small, durable settings file at `.prikk/config` — never in
the worktree, so a checked-out or imported file can never set one. One `key = value` per line; blank
lines and `#` comments are allowed. An unknown key, a duplicate key, or an invalid value (zero,
negative, non-integer) each refuse, naming the line, never a silent fall back to the default. The
only key today is `incoming.max-object-bytes`. `get`/`list` print the effective value and its source
(`(default)` or `` `.prikk/config` ``); `set` validates then writes atomically; `unset` restores the
default. **`set` rewrites the whole file and `unset` removes it, so a comment you wrote by hand — which
the format allows — is dropped without a word:** keep notes somewhere else. An older `prikk` build simply does not read this file — it has no effect on that build's
own behavior, and no error results from a repository holding one.

**`verify --format json` (`verify-report-v1`) carries the item-level facts the text prints.** Beside
`verdict`, `active_sessions`, `stages` and `unreached_objects` it carries these keys, each from the very structure the text line is
printed from:
- **`object_items`**: `{"scanned": N, "failed": M}` (the text's `object items: N scanned, M failed`).
- **`failed_objects`**: one entry per failed object, typed: `object_type`, `object_id` (the object's id when
  the record decoded far enough to have one, **`null`** when the container frame itself is unreadable),
  `locator` (a display-only container path with a byte offset, as the text prints it), `class` (`corrupt`, or
  `outside-version-rule` for a path this version's own rule refuses, which a newer `prikk` may have
  written), and `message` (display text; never the only field).
- **`unverifiable_author_signatures`**: the count the text prints, patches whose AUTHOR key id has no
  recorded key material (not a failure).
- **`block_seals`**: one entry per Block whose publication trust was checked (reached from committed state;
  an unreached Block is in `unreached_objects`): `block_id`; **`sealed_by`**, the MAINTAINER key ids the
  Block records, as recorded and never as trusted (the same field and the same function as `log --format
  json`'s `sealed_by`, so the two cannot differ, and it reads the same before and after `trust maintainer
  remove`); **`trusted_by`**, the one adopted key whose signature verified, or `null` (the text's `sealed
  blocks:` lists the blocks where it is not `null`; here a Block is one entry however many records hold it); and `sealed_by_signatures`, each signature's own
  outcome (`sound`, `unverifiable`, `invalid`, as `bundle preview` reports them), beside `sealed_by` and
  never inside it. So "how many of these blocks did key K seal" is a count over `sealed_by`, answerable
  before a removal and after it.
  **When the list is whole:** when `stages` reports `objects` as `evaluated` **and** `failed_objects` is empty,
  `block_seals` holds every sealed Block reached from committed state. A damaged Block is named in `failed_objects` and is
  not in the list, so a shorter list beside a non-empty `failed_objects` is that damage, not a missing seal. Both conditions are fields the document already carries. Held by `crates/prikk-cli/tests/verify_and_doctor/
  step0c_block_seals_whole.rs`: a sound repository (the list is `log`'s blocks), a damaged Block (3 listed become 2, a `block`
  in `failed_objects`), and one-byte damages to the block, RefState, patch, blob, index, ref-log, pointer-index and trust
  containers, where the list is whole in every row in which the two conditions hold.
- **`publication_trust_issues`**: the text's `publication-trust [code]` lines, typed: one entry per signature
  that did not count, `{"code", "object_type", "object_id", "key_id", "outcome"}`. `outcome` is
  one of **three** values: `unverifiable` (the key is not adopted here), `invalid` (the key is adopted and the
  signature does not verify: a forgery, or another maintainer using the same key id), or `unsigned` (the object
  has no MAINTAINER signature at all; its `key_id` is `null`). `unverifiable` and `invalid` are the values
  `bundle preview`'s `sealed_by_signatures` uses (which also has `sound`); **`unsigned` appears only here**.
  An issue about no object (an unreadable trust policy) has `null` object fields. `block_seals[].
  sealed_by_signatures[].outcome` is one of `sound`, `unverifiable`, `invalid` (an object with no signature
  has no entries there).
- **`sealed_path_collisions`**: one entry per distinct pair of paths that are one name under this version's
  Unicode case folding and normalization and are held by a sealed *tip*: `{"block_id", "first_path",
  "second_path", "blocks"}`, the paths escaped. A tip is a reached block no other block derives its state from,
  the state `extract`, `checkout` and `branch switch` would write. **`blocks` counts tips, not every block that
  holds the pair**: it is the number the way out acts on, because renaming one path and sealing again clears the
  warning for every tip it changes; an earlier block of a branch that has since renamed one of them is history
  and is not counted. `block_id` is the first such tip. A warning, never a failure (`verify` exits `0`).

**Which object each `sealed_by` lists.** `log` and `verify` list the **Block's** MAINTAINER signatures;
`bundle preview` lists the **delivered tip RefState's**. They are different objects and can differ: when
another signer's copy of a stored Block arrives it is merged as one superseding record carrying the union of
both signature sets, and the local RefState gains nothing. A Block stored twice that way is one entry in
`block_seals`, the current (latest) record's, and the text's `sealed blocks:` lists it once as well.

**More of `verify-report-v1`, always written** (the field-by-field contract is [JSON output](json.md)):
- **`ref_publication_issues[]`**: `{"code", "ref_name", "message", "blocking"}`, every ref-publication finding the text prints. **A publication
  still in flight is `blocking: false`**: `verdict.ok` stays true and the exit code is `0` (the text prints `ref publication issues: 0` and the
  finding on its own line); a lead the publisher left behind is `blocking: true`.
- **`message`** on each `publication_trust_issues[]` item. The array keeps its meaning: every item blocks.
- **`ways_out[]`**: `{"kind", "message", "repair"}`, the way out of each finding the verdict fails on. `repair` is typed from the finding, never parsed
  from `message`: `{"action", "argv", "plan_first"}` with `action` one of `command`, `sound-copy`, `wait`, `manual`. **`argv` is `prikk`'s arguments
  only** (never a program name or a shell string), names no repository (run it in the one whose report it is) and is empty unless `action` is `command`; **`plan_first: true` means run it with
  `--plan-only` first**; `prikk` never runs a repair. **Neither adopting a key nor `seal` is ever an `argv`:** a trust decision and an authoring decision are a person's.
- **`warning_counts`**: one integer per kind of warning line the text prints, always all present (the keys are listed in
  [`verify-report-v1`](json.md#verify-report-v1)); their sum is the number of `warning:`
  lines plus `signature-envelope` lines of the text.
- **`trailing_partial_bytes[]`**: `{"container", "bytes"}` for each container that ends in an incomplete record, the non-zero lines of the text.
- **`unreached_withheld`**: true exactly when the text withholds its list of unreached objects because a writer holds the active lock. Read the
  pair: with it true, `unreached_objects[]` can hold that writer's work in progress, not leftovers.
There is no severity in `verify`: `blocking` and `verdict.ok` are its decisions.

**Received history signed by a key this repository has not adopted is information, not a failure.** `verify` prints, **only when there is some**,
`received history signed by unadopted keys: N` and one `received-unadopted [PRIKK-TRUST-RECEIVED-UNADOPTED]: received history signed by <key>, which
this repository has not adopted, is not verified (…)` line per object and signing key, with the `prikk trust maintainer add` line that adopts the key;
`--format json` carries the same items in **`received_unadopted[]`** (`{"code", "key_id", "message", "object_id", "object_type"}`, always present, empty
when there are none; **never an item of `publication_trust_issues[]`, and no `repair` or `argv`**: adopting a key is a person's decision). The rule is
one: an object that **only `remotes/` refs reach**, signed only by unadopted keys. **Anything an open local ref reaches stays a failure** (what only closed
branches reach is noted as set aside, in `closed_branch_set_aside[]`): a
branch or a tag at that block (any ref that is not under `remotes/`) makes its `publication-trust` finding a failure again, and deleting that local
ref makes it information again. An object with no MAINTAINER signature, or signed by an adopted key whose signature does not verify, is a failure
wherever it is reached. **A block or ref-state stored more than once (a later record carries the signatures of the earlier, which is how a signature that arrived later is merged in) is judged at its latest record**, the one every reader sees: an earlier record that the later one replaced is not a finding, and a bad signature under an adopted key that the earlier record held is still reported, because the later record holds it too (0.70.0; before, `verify` judged every stored record and a record stored first from a damaged file failed it for good). A report whose only trust findings are `received_unadopted[]` items exits **`0`**; `doctor` prints each as an `info`, never an
error. (`archive verify` already says *not checked: MAINTAINER key \<id\> is not carried by this archive*; it has no `remotes/` side to classify.)

**Exit codes.** `0` — the operation succeeded and did what was asked. `1` — operational failure:
verification findings, an integrity failure, a refusal, a dirty worktree. `2` — usage error: an
unknown argument, a missing required flag, a duplicate flag. Graded verification results are in
`prikk verify --format json`, not in the exit code.

**A closed or failing standard output stops the printing, never the work** (0.69.0). When the reader of `prikk`'s output goes away (`| head -1`, a pager quit early) the rest of the output is dropped and the
command goes on to its end: a command that has taken a lock or begun a write finishes it, releases its locks, and leaves with **its own** exit code, so `prikk sync seal … | head -1` seals every claim, and a
reader closed early is still `0` with nothing on stderr. When the output **fails** (a full disk behind a redirect, say) the work is finished in the same way, and the command then says
`error: failed printing to stdout: …; the command itself ran to its end, and what it does to the repository was done` and exits `1` (or keeps its own non-zero code, and then ends at *the command itself ran to its end*, which says nothing of what it did). Before 0.69.0 a closed standard output ended the process at the first
write that found it closed, with a `0`, and a lock held or a write begun stayed as it was. **A closed or failing standard error is the same** (0.70.0): `2>/dev/full`, `2>&-` and `2>&1 | head -c0` stop the printing of the notices and the error line and nothing else. Every line `prikk` writes to standard error goes through one writer, which drops what it cannot deliver; a command that has taken a lock or begun a write finishes it, releases its locks, and leaves with **its own** exit code, so `prikk sync seal … --claims c.txt 2>/dev/full` seals every claim and the next `commit` works. Before 0.70.0 the first diagnostic a closed standard error could not take panicked the command with exit `101` and its work not done (a `sync seal` into it left its blocks and files half written, and a later `doctor` named an interrupted materialization). When standard output and standard error both fail, the outcome is the exit code and nothing is printed. On Windows the closed pipe is the condition that applies (`/dev/full` and `2>&-` are shell conditions of Unix).

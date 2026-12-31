# Troubleshooting

Search this page for the words you saw. Each entry is headed by a message `prikk` prints (`<path>` stands for the part that varies), says what it means, and then what to do. The entries are in sections:

- [Setup and keys](#setup-and-keys)
- [The worktree](#the-worktree)
- [Branches and refs](#branches-and-refs)
- [History and integrity](#history-and-integrity)
- [Trust](#trust)
- [Sync and bundles](#sync-and-bundles)
- [Locks and crashes](#locks-and-crashes)
- [Something not listed here](#something-not-listed-here)

If you do not know where to start, run `prikk verify`, then `prikk doctor`. `verify` changes no history and plain `doctor` repairs nothing, and each finding comes with its next step: a `way out` line from `verify`, a recommendation from `doctor`. What a finding means: [Integrity](../reference/integrity-recovery.md). What a command does and refuses: [the command pages](../reference/commands.md).

## Setup and keys

`prikk key status` reports each key's state without a commit or a seal to provoke it, and exits `0`: the file in effect, whether it is usable, and if not, why (`reason:`). See [Can I Sign Here?](security-setup.md#can-i-sign-here), and [Where your keys live](first-run.md#where-your-keys-live) for the key directory.

### `error: author signing is required: no seed at <path>. Create one with …`

There is no author seed where prikk looked, and every commit is signed. The message names the file and three ways out:
- `prikk key generate --out <path>`. On Windows, where `--out` refuses, the route is [another one](../reference/commands/start.md#the-route-to-a-new-key-per-platform): `prikk key generate`, then save the seed and its key id as the message names.
- `prikk setup` in a new project directory.
- Set `PRIKK_AUTHOR_SEED_FILE` to a seed file you already have.

If you made a seed and this still appears, `prikk key status --role author` shows the path prikk resolves. `reason: override-missing` means `PRIKK_AUTHOR_SEED_FILE` is set and names no file.

### `error: maintainer signing is required: no seed at <path>. Create one with …`

The same as [the author case](#error-author-signing-is-required-no-seed-at-path-create-one-with-), for the maintainer seed that `seal` signs with: a second key, distinct from the one `commit` uses (see [the tutorial](tutorial.md#sealing--and-the-second-key)). The variable is `PRIKK_MAINTAINER_SEED_FILE`.

### ``error: <path> is readable by group or other (mode <mode>); run `chmod 600 <path>` ``

A seed file that group or others can read is not used. Run the `chmod` the message names. Until then `prikk key status` reports `reason: readable-by-others (mode <mode>)`. Unix only: on Windows the key directory is `%APPDATA%\prikk`, which is per-user by the platform's own permissions.

### `error: <path> holds <n> bytes, not a whole seed (64 hex characters and a newline), as an interrupted setup or key generate leaves it; …`

The seed file holds fewer than 64 hex characters. prikk cannot tell a file a killed `setup` or `key generate` left from a seed that once signed and was damaged later, so the message gives both ways out:
- **This key never signed anything** (a new install): remove the seed and its `.key-id` file (the message names both; prikk never deletes a key file), then run the command again.
- **It did sign:** the seed is damaged. Restore it from your backup; the message names the key id, which says which backup. Do not remove the files: they hold that key's name.

The key-id file has two messages of the same shape, with the same two ways out:
- ``author signing refused: <key-id file> holds <n> bytes, not a whole key id, as an interrupted setup or key generate leaves it; …``;
- ``author signing is required: <key-id file> is here and <seed> is not: no key exists here, …``.

`prikk key status` lists a `<name>.tmp.<pid>.<n>` beside a key file as a `temporary file:` line: a copy a killed run left. prikk never uses it, and you can remove it.

### `error: <path> must be 64 hex characters, got <n>; this is not a seed …`

The file is longer than a seed, or shorter and holds a character that is not hex. (A shorter file of hex digits only reads as the interrupted one above.) A file of the right length with a character that is not hex reads ``<path> contains a non-hex character; this is not a seed …``. A killed run leaves neither, so the way out is your backup: restore the file (the key id is in the `.key-id` file beside it). `prikk key status` reports both as `reason: undecodable`.

### `error: author signing refused: <key-id file> holds key id <id>, but the seed at <path> derives <other> -- the file does not belong to this seed. …`

The key-id file beside the seed names another key: the seed was replaced, or the file was copied or edited. Restore the seed the file belongs to, or restore the file from your backup. Removing the file would make the key sign under the legacy id `author` or `maintainer`, not under the id the file held ([a seed with no key-id file](first-run.md#a-seed-with-no-key-id-file)). To sign under an id of your choosing, set `PRIKK_AUTHOR_KEY_ID` or `PRIKK_MAINTAINER_KEY_ID`; never edit the file. For the maintainer key the message begins `maintainer signing refused:`. `prikk key status` reports `reason: key-id-file-mismatch`, with both ids.

### `error: cannot write the seed to <path>: the directory <dir> does not exist; create it first (…), …`

`prikk setup` with `--author-seed-out` or `--maintainer-seed-out`, and `prikk key generate --out`, write into a directory you name, and prikk does not create it. Run the `mkdir -p <dir>` the message names, then the command again. Nothing was written: no repository, no seed. A file where the directory should be reads `<dir> is not a directory`; a directory you cannot write into reads ``the directory <dir> is not writable: … ; fix its permissions (`chmod u+wx <dir>`) or name another directory``.

### ``error: precondition not met: no maintainer key is adopted in this repository yet; run `prikk trust maintainer add` (…)``

Your maintainer key exists, and this repository does not trust it yet. Adopt it once per repository: run `prikk trust maintainer add --key-id <id> --public-key <hex>` (`prikk key status --role maintainer` gives the id, `prikk key public --role maintainer` the public key), then seal again.

The message's parenthesis names the other cause: a trust policy container that replays empty reads the same. If you know a key was adopted in this repository before, run `prikk doctor`.

### `error: precondition not met: no adopted maintainer key can be read: the trust policy container holds <n> byte(s) that are not a whole snapshot (…); …`

The trust policy file was cut short, or its first adoption was interrupted. The message reads the same in every format. **The way out is three steps, in this order:**
1. `prikk doctor --repair-tails`, which removes the partial bytes (`trust policy: truncated <n> trailing byte(s)`);
2. `prikk trust maintainer add` with the key's id and its **original** public key;
3. the command again.

The message names the first two. Repair first in every format: in a repository of format 8 or below, `trust maintainer add` refuses while the partial bytes are there (`the trust policy container has an incomplete tail at byte offset 0 …`, naming `--repair-tails`). From format 9 it writes the trust chain and does not meet those bytes, but `doctor --repair-tails` still removes them.

### ``error: precondition not met: <path> already holds a repository; to use your existing maintainer key here run `prikk trust maintainer add --key-id <id> --public-key <hex>`, or pick a different directory for a new project``

This directory already holds a repository with history, a queue or an adopted key, so `prikk setup` did nothing. The sentence names the step that fits your key: the `prikk trust maintainer add` to run, that nothing is left to adopt, or the new key to make ([what `setup` refuses](../reference/commands/start.md#what-setup-refuses), [A second project](first-run.md#a-second-project)). To start a new project, point `setup` at another directory. A directory that holds only what `init` makes is not refused: `setup` finishes it.

### error: precondition not met: no prikk repository at \<path\>

There is no `.prikk` in the directory you ran the command in, or in the path you passed. Run the command in a repository, pass its root as the path, or make one with `prikk setup <path>`.

### error: precondition not met: .prikk is a symbolic link (to \<target\>); …

prikk does not follow a symbolic link to its repository directory. Run prikk where the repository is (the message names the link's target), or move that directory here in place of the link. Nothing was written.

### error: precondition not met: .prikk is not a directory (it is a regular file); …

The `.prikk` here is a file (the message names its kind: a regular file, a FIFO, a socket, …). prikk never reads, writes or deletes it. Move it out of the way, then run the command again, or run `prikk setup` there to make a repository. With `--format json` the refusal is `refused`. All three refusals are decided when the repository is opened: [a path with no repository](../reference/commands.md#a-path-with-no-repository).

### ``error: precondition not met: the format marker .prikk/FORMAT is absent: an `init` did not finish here: `prikk init` finishes it``

`.prikk` holds only what a killed `prikk init` leaves, and no marker (or an empty one). Run `prikk init`: it finishes the repository and writes the marker last. A repository that holds more reads as the next entry.

<a id="format-marker-lost"></a>

### ``error: integrity error: the format marker is lost (.prikk/FORMAT is absent): `prikk format upgrade` verifies the repository and writes …``

The repository holds more than `init` makes, so the format number it had cannot be read back, and `init` refuses to guess: its own message begins ``if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, …``. An empty marker reads `(.prikk/FORMAT is empty)` in the same sentence. Run **`prikk format upgrade`**. It runs `prikk verify`'s check and, only if that passes, writes the marker and says which format it chose and why ([which one](../reference/release-compatibility.md#repository-format-transitions)). It changes no history and no keys.
- **If it wrote format 9, read its `limit:` line.** A format-10 repository that lost its anchor as well as its marker also reads as format 9, and the anchor does not protect it. A second `prikk format upgrade` moves it to format 10 and makes a new anchor from the chain as it is then, so check the adopted keys first (`prikk trust maintainer list`).
- **If it refuses**, nothing is written, and `prikk verify` cannot say why (it needs the marker too): restore a sound copy, as the message says ([Restore](backup-restore.md#restore)). If a killed `format upgrade` left its lock, `prikk unlock` lists it.

### ``error: integrity error: the repository format marker .prikk/FORMAT holds "<bytes>", which is not a well-formed format marker (one of … followed by a newline): …``

`.prikk/FORMAT` is there and damaged: a number without its newline (`10`), more than one newline, a carriage return, or text that is not a number. The message quotes what it holds, escaped (at most 64 bytes). A damaged marker is a lost one whose number is not known, and the way out is the same: **`prikk format upgrade`**, as [above](#format-marker-lost), or a sound copy. With `--format json` the refusal is `damaged-repository`.

### ``error: integrity error: the repository format marker .prikk/FORMAT holds "<n>\n", and <files> hold …, so the marker is damaged: …``

The marker says 6, 7 or 8, and the repository holds a trust chain, its witness or its anchor, which only format 9 and above write. The marker is the damaged part: it was edited, or restored from an older copy. Do not edit it again. **Run `prikk format upgrade`**, as [above](#format-marker-lost); if it refuses, restore a sound copy. With `--format json` the refusal is `damaged-repository`.

### `error: unsupported format version: <n>`

The marker names a format this prikk does not read, such as `13`: a newer prikk may have made the repository. prikk never touches it, `format upgrade` included. Use the prikk that made it ([release compatibility](../reference/release-compatibility.md)).

### `error: integrity error: <path>: read target is not a regular file`

What is at `<path>` is not a file: a directory, a socket, a device or a link stands where prikk keeps one (`.prikk/cache/commit-index.v2` is the one met in practice; *stat target* and *mutation target* say the same of a file's state and of a write). prikk reads or writes nothing through it, and nothing was changed.

A file under `.prikk/cache` holds only what `prikk doctor --rebuild-caches` rebuilds, so remove what is there (an empty directory: `rmdir <path>`; anything else, after you have looked at it) and run it. For `commit-index.v2`, **`doctor --rebuild-caches` refuses with the same sentence until it is removed.** A directory at `trusted-history.v1` is refused with its own sentence (*… is a directory, not the file prikk keeps there, and prikk does not remove what it did not write: move it out of the way …*; see [the cache entry in Trust](#info-prikk-doctor-trusted-history-cache-damaged-the-trusted-history-cache-prikkcachetrusted-historyv1-is-damaged-it-stops-nothing-and-grants-nothing-and-verify-does-not-read-it)). For any other path under `.prikk`, do not remove it: restore from a copy ([Restore](backup-restore.md#restore)).

### `error: i/o error: <path>: Permission denied (os error 13)`

A write to a file under `.prikk` was refused by the operating system, and the message names the file. For a path under `.prikk/cache` (`commit`, `doctor --rebuild-caches`), the directory is not writable by the user running prikk: make it writable (`chmod u+w .prikk/cache`, or give it back to the user that owns the repository) and run the command again. The refused write left nothing behind.

The same message naming a **working file or folder** (`commit`, `diff`, `worktree-status`, `doctor --rebuild-caches`) means this user may not read or enter it: give the permission back (`chmod u+r <file>`, or `chmod u+rx <folder>`) and run the command again. Do not move the file away and `commit`: the commit then records the file as **deleted**, and its content is out of the next state. `verify` and `doctor` do not fail for it: for the commit-index, a path that does not hold a readable file is an entry that does not match (a cache; nothing recorded is wrong).

### `error: i/o error: repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities`

You ran a command that writes (`init`, `commit`, `seal`, …) on a platform other than Linux, macOS or Windows. Commands that only read (`verify`, `log`, `status`, `doctor`) work wherever prikk builds; writing does not ([Platforms](../reference/platform-support.md)).

## The worktree

`prikk worktree-status` lists what `commit` would record and what it would refuse, without committing ([Worktree Status](../reference/commands/record.md#worktree-status)).
Two states print no message of their own: files that came back or were lost after a power loss on Windows
([platform support, residual (a)](../reference/platform-support.md#the-windows-residuals)), and a repository on FAT or exFAT, where no
executable bit is kept ([platform support](../reference/platform-support.md#what-is-not-covered-here)).

### `error: precondition not met: worktree has no node-addressed changes to commit`

The worktree matches the last commit or seal: no new, edited or deleted file. Change something first. If you did edit a file and
`verify` or `doctor` reports [`PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`](#prikk-doctor-commit-index-divergence), the commit-index hides the edit; follow that entry.

Where the sentence goes on *; skipped, because commit never reads a nested repository's own `.prikk`: \<path\>*, `<path>` is another repository's own directory: not part of this repository, never read. A file beside it is committed ([more](../reference/commands/record.md#a-nested-repository-is-skipped-and-named)).

### `error: precondition not met: <path>: worktree symlink authoring is out of scope`

`commit` found a symbolic link where it records a regular file: an untracked link, or a tracked file replaced by one, a dangling link
included. prikk does not record symbolic links. Replace the link with a regular file, move it out of the repository, or add it to
`.prikkignore` ([Ignoring Files](ignore.md)), then commit again. `worktree-status` counts the same paths in `refused paths:` and
marks each `[refused: …]`.

### `error: precondition not met: <path>: existing TextFile cannot accept non-UTF-8 content`

A file recorded as text holds bytes that are not UTF-8. prikk does not change a file's kind from text to binary or back. Restore UTF-8
content at that path, or delete the path, commit, and add the file again as a new one.

### `error: precondition not met: <path>: this name is not in Unicode normalization form C (NFC), …; its NFC spelling is <nfc>. …`

The name spells an accented letter as a base letter and a combining mark (`e` then U+0301) instead of the single character (`é`,
U+00E9). Another tool made it (macOS and some archive tools do), and prikk never renames a file for you. The message writes non-ASCII
characters as `\u{..}` and gives the NFC spelling: rename the file to it, then commit again. If a file with that spelling is already there,
keep one of the two and rename or remove the other.

### `error: invalid name: this version … does not accept <U+XXXX> (<kind>) in a repository path: <path>`

The name holds a character no repository path may hold: a control character, a noncharacter, a line or paragraph separator, a
bidirectional control, or an invisible format character such as the zero width joiner (U+200D). Rename the file without it; `format upgrade`
does not change this. The same character in history written by another version is reported as outside what this version accepts, not as
damage ([Paths](../reference/path-safety.md)).

### `error: invalid name: backslashes are not allowed in repository paths`

A file's name cannot be a repository path: here it holds a backslash. A name that is not UTF-8 reads `invalid name: worktree path is not
valid UTF-8: <name>`. `commit` refuses the whole commit rather than skip the file; `worktree-status` counts it in `unsupported paths:`.
Rename the file, or exclude it in `.prikkignore` ([Ignoring Files](ignore.md)).

### `error: invalid name: case-insensitive path collision involving: <path> and <path>; the two are one name once Unicode case folding and normalization are applied, …`

`seal` (and `checkout`, `branch switch`, `extract`) found two paths that a case-insensitive or normalizing file system (macOS, Windows)
would make one file. The check is strict on every platform: `Strasse` and `straße`, `É` and `é`, and an NFC and an NFD spelling of one
name all collide. Nothing was sealed or written; `commit` records both, and the refusal comes at `seal`. Rename or remove one of the two,
commit and seal. For a checkout, the history itself holds both: see the next entry.

### `warning: the sealed tip block <id> … holds two paths that are one name under this version's Unicode case folding …`

`verify` and `doctor` found a branch tip, sealed by another version, that holds two such paths. The history is valid, and `verify` does not
fail on it. But `extract`, `checkout` and `branch switch` refuse to write both, so the tip cannot be written out as it is. Rename one
(`prikk mv <one> <new name>`, then `commit` and `seal`); the new tip has no collision and the warning goes away.

### `PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED`

`.prikk/worktree.baseline` records which state the worktree was last written from; it lets `commit` refuse a worktree that is
[behind its branch](#error-precondition-not-met-refusing-to-commit-ref-is-now-at-block-block-and-this-worktree-was-last-written-from-block-block--run-prikk-branch-switch-ref-).
Run `prikk branch switch <the current branch>`. Where the worktree matches the branch it writes the record, says `recorded the worktree's
baseline for <ref>`, and changes no file. `doctor` warns only where that command would write it. If you have uncommitted changes, commit or
restore them first (`prikk worktree-status` lists them).

### `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`

The worktree holds the current branch's files, and its record still names the branch it was switched from
([what older releases left](../reference/release-compatibility.md#what-older-releases-left)).
Run `prikk branch switch heads/<name>`, the command `doctor` and the refusals name. Do not commit onto the branch you left: the commit
would record `heads/<name>`'s files as your changes. If such a commit is already queued, do not seal it: `prikk uncommit <patch-id>` takes
it out and changes no file (it takes the newest queued commit, so take later ones back first). Then run the switch.

### `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`

The commit-index (`.prikk/cache/commit-index.v2`) lets `commit` skip reading a file whose size, times and identity match what it
recorded ([which files `commit` reads again](../reference/commands/record.md#which-files-commit-reads-again)). It is a cache and holds no history: nothing recorded is wrong. A path that is not a regular file (a folder, a link, a pipe, a file gone, a parent that became a file) is not a disagreement: `commit` reads what stands there, and `verify` and `doctor` say nothing. For any other disagreeing entry they report what `commit` would do with it:

- **`commit` would not read the file, and leaves the edit out.** `verify` prints `error: commit-index cache disagrees with the worktree for
  at least one path` and `doctor` prints `error [PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE]: … the edit is left out of the commit`. `commit`
  meanwhile says [`worktree has no node-addressed changes to commit`](#error-precondition-not-met-worktree-has-no-node-addressed-changes-to-commit).
- **`commit` reads the file again**, for any other disagreement, such as a damaged hash. Nothing is left out: both commands print a
  `warning`, and the next commit corrects the entry.

Run `prikk doctor --rebuild-caches` (`--plan-only` first to see what it reads). The next `commit` then records the edit.

### ``error: precondition not met: checkout target for <ref> is not a checkpoint, so it carries no snapshot (…); use `prikk checkout --patch-plan --ref <ref>`, which replays without one``

`--snapshot-plan` and `--snapshot-materialize` need a snapshot, and `seal` writes one only at a ref's first block and every 64 blocks after
it. Most blocks have none; nothing is missing. Use the replay route the message names (`--patch-plan`, then `--patch-materialize`).

### ``error: precondition not met: the worktree was materialized from the snapshot of Block <block> on <ref> and is not replay-verified; run `prikk verify` to replay the repository and clear this``

`checkout --snapshot-materialize` wrote the block's signed snapshot, and this repository has not replayed that block. Until it has, the
commands that turn the worktree into history refuse ([which](../reference/commands/read.md#a-snapshot-worktree-is-provisional-until-prikk-verify)). Run `prikk verify`. When it
finds nothing wrong it prints `provisional worktree: replay-verified; marker cleared`, and the commands work again. If it prints
`provisional worktree: kept`, fix what it reported first.

### ``error: precondition not met: <old> -> <new>: the source is present in the worktree again, so the declared move is not what the worktree holds. Run `prikk mv <new> <old>` to drop the declaration, or `prikk mv <old> <new>` to make the move again``

A `prikk mv` declared that `<old>` became `<new>`, and the worktree says otherwise: most often the move was undone with a shell `mv`.
`worktree-status` counts it in `refused declarations:`. Run one of the two commands the message names: `prikk mv <new> <old>` drops the
declaration, and `prikk mv <old> <new>` makes the move again. Moving the file back by hand does not drop the declaration; moving it forward
by hand again makes the move hold. If both paths exist, `prikk mv` refuses either way until one copy is set aside
([Declared Moves](recording.md#declared-move-and-rename-authoring)).

### `error: precondition not met: the worktree is not clean against <ref>: <path> (modified); commit it, or restore those files, before switching (…)`

`branch switch` replaces the tracked files with the other branch's, so it refuses while any of them differs from the branch you are on.
Each path is listed with what differs: `modified`, `missing`, `unsupported-path`, or `mode` (only the executable bit; `modified, mode` is
both). Commit the changes, or restore the files (a `chmod` back for `mode`), and switch again. Untracked files do not count and are never
touched. `merge --into`, `branch create --from`, `sync seal` and the `--adopt` imports onto the current branch refuse in the same words,
ending `before <action>` ([commands that move the current branch](../reference/commands/record.md#commands-that-move-the-current-branch)).

Where the message says ``its record says nothing was written here, so `commit` cannot record these yet``, the record is one an older
`init` wrote over history ([what older releases left](../reference/release-compatibility.md#what-older-releases-left)), and `commit`
refuses over it too. To keep your changes: take back a declared rename (`prikk mv <new> <old>`), move the changed files aside, run
`prikk branch switch <the current branch>` (it writes the record and brings back a deleted file), redo your changes and commit. To give them
up: restore the listed files (`prikk cat --path <path> --ref <the current branch> --output <path> --force`) and switch.

Where it goes on ``a run stopped part-way: …``, a checkout or switch was interrupted ([that entry](#error-precondition-not-met-worktree-materialization-was-interrupted-so-the-worktree-is-not-verified-against-its-baseline-and-nothing-can-be-committed-run-command-to-finish-it-)): for each file you
changed, keep a copy and put the file back as `<ref>` holds it (`prikk cat --path <path> --ref <ref> --output <path> --force`), then run the
command the message ends with. A tracked file moved aside reads as `missing`, and the next run refuses it unless `<ref>` has no such file.

### `error: precondition not met: the worktree is not clean against <ref>, which is closed: <path> (modified); keep a copy of your changes, restore those files, switch, then put your changes back: …`

A switch away from a closed current branch removes that branch's files, so the worktree must match it first. Keep a copy of your changes,
restore the listed files with the `prikk cat … --force` the message names (`prikk mv <new> <old>` takes back a declared rename), switch,
then put your changes back.

### `error: precondition not met: refusing to switch to <ref>: <n> in the way of its files: <path> (<why>); move them aside and run the switch again (nothing was written)`

A file of the other branch would land on a path that holds something that is not part of the branch you are on: usually an untracked file
of the same name (`a file that is not part of the branch being left`), or a file with the right content and another executable bit (`its
mode is not the one to be written`). Move the listed paths aside, or `chmod` the file to match, and switch again.
Where it says `differs, and the worktree's record says nothing was written here`, the record is the older `init`'s of the entry above: the
file may be your branch's own, with your change. Move it aside, run the switch, and put your change back.

### `error: precondition not met: <n> file(s) are in the way of <ref>'s files: <path> (…); move them aside before <action> (nothing was written)`

A command that moves the current branch (`merge --into`, `branch create --from`, `sync seal`, `archive import --adopt`, `bundle import --adopt`)
found an untracked file where it would write one of the branch's new files. Nothing was written. Move the listed paths aside and run the
same command again. `bundle import --adopt` says it after `not adopted:`, exits `0` and keeps the history as `remotes/<ref>`.
If the file appeared after the branch moved (another program wrote it in between), the message reads `<ref> was published, but <n> file(s)
are in the way of materializing it into the worktree: …; move them aside, then run prikk branch switch <ref> to finish`. The branch is
published; the switch writes the files.

### ``error: precondition not met: refusing to commit: <ref> is now at Block <block>, and this worktree was last written from Block <block>; …; run `prikk branch switch <ref>` …``

The branch moved and the worktree was not written from it: an `archive import`, a `sync seal` or a `merge` moved it, or you commit with
`--ref` onto a branch other than the one the worktree was written from. Committing would record the files you did not receive as deleted,
or undo what moved the branch. The message lists the paths and ends with the command that brings the worktree up to date: run it, then commit
again. `worktree-status` reports `behind <ref>` ([the worktree is behind its branch](../reference/commands/record.md#the-worktree-is-behind-its-branch)); after `commit --ref` for another branch it
lists the files that branch has and the worktree lacks as `missing`, with no `behind` line.

The message names other ways where the switch would refuse:
- **You changed a file after the worktree was written:** keep a copy of your change, restore the recorded file with `prikk cat --path <file> --ref <block> --output <file>
  --force`, run the switch, put the change back and commit; or commit it where the worktree was last written, `prikk commit --ref <x>`, then
  `prikk seal --allow-no-audit --ref <x>`, and the switch goes through (the change then lives on `<x>`).
- **The branch's queue moved** (the message begins `<ref>'s queue holds <n> commit(s) this worktree was not written with`): run the
  `prikk seal --allow-no-audit --ref <ref>` it names first, then the switch.

### `error: precondition not met: refusing to materialize: <n> path(s) in the way: <path> (<why>); move them aside, or commit them on their own branch, and run the checkout again (nothing was written)`

A checkout that writes would overwrite the listed files. The reason is `an existing file with different content`, `an existing file with a
different mode` (the executable bit is your change; `chmod` it back, or move or commit it) or `not a regular file`
([the others](../reference/commands/read.md#a-refused-checkout-writes-nothing)). Move the paths aside or commit them, and run the checkout again.

### ``error: precondition not met: refusing to materialize: <ref> does not have <n> file(s) this worktree was last written with, and this checkout would leave them for a later `commit` to record: <path>; …``

The checkout writes its ref's files and would leave the listed ones, which the ref does not have, for the next `commit` to record as yours.
Nothing was written. Run `prikk branch switch <ref>`, which moves to the branch and removes them; or `--patch-materialize-delete` where the
message names it; or move them aside and run the checkout again. With no worktree record the message says `the current branch (this worktree has no record)`, and
with an older `init`'s record `(this worktree's record says nothing was written here)`: the current branch is taken as what is being left,
and the ways out are the same ([more](../reference/commands/read.md#a-checkout-leaves-no-file-of-another-tree-behind)).

### `error: precondition not met: refusing to materialize: the commits queued for <ref> hold <n> file(s) its sealed tip does not, and this checkout writes the sealed tip: <path>; …`

A checkout writes the sealed tip, and the listed files are only in commits not yet sealed. Run `prikk seal --allow-no-audit --ref <ref>`,
then the checkout again. To take one file from the sealed tip without sealing, `prikk cat --path <path> --ref <ref> --output <path>`
(`--force` to replace a file that is there).

### `error: precondition not met: refusing checkout deletion because <n> candidate(s) are unsafe: <path> (<why>); nothing was written`

`--patch-materialize-delete` would delete a file that differs from what history deleted, in its bytes or its mode
([the two reasons](../reference/commands/read.md#what-checkout-refuses)). Restore or move the listed files (a `chmod` to the mode named), and
run it again.

### `error: precondition not met: <path> changed during the checkout, so the worktree is partly written; …`

A file the checkout had checked changed before it was written, usually because another program wrote it at the same moment. The checkout
stopped part-way and marked the worktree interrupted. Move that file aside, then run the command the message names (the next entry).

### ``error: precondition not met: worktree materialization was interrupted, so the worktree is not verified against its baseline and nothing can be committed; run `<command>` to finish it (…)``

A checkout or `branch switch` stopped part-way: a crash, a kill, or the change above. `commit` cannot tell a file you deleted from one the
stopped run never wrote, so it refuses and names the one command that finishes the run: `prikk branch switch <ref>`, `prikk checkout
--patch-materialize --ref <ref>` or `prikk checkout --patch-materialize-delete --ref <ref>`. `prikk status` prints the same command after
`interrupted materialization:`, and `doctor` warns `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`. Move aside any file the stopped run named,
then run that command.

Where a file you changed is a file of the branch, [the entry on a worktree that is not clean](#error-precondition-not-met-the-worktree-is-not-clean-against-ref-path-modified-commit-it-or-restore-those-files-before-switching-)
says what to do first.

Until the run is finished, a switch or checkout of another ref refuses before it writes anything: `a switch of <ref>
stopped part-way; run … to finish it first, then run this command again`. Which commands are held, and which finish the run instead:
[the interrupted marker](../reference/commands/record.md#the-interrupted-marker).

#### The command it names is a checkout of a tag

Since 0.73.0 a `checkout` of a tag refuses before it writes anything, naming `prikk extract --ref tags/<name> <new directory>`, and a marker that
0.63.0 to 0.72.0 left after a `checkout` of a tag counts as one that names no target: `status` and `commit` name `prikk branch switch <the current branch>`, and
it works. In 0.72.0 and before, where the message names `prikk checkout --patch-materialize --ref tags/<name>` (or `--patch-materialize-delete`), that command
refuses: `error: invalid name: ref namespace is reserved: tags/<name>`. A `checkout` that writes takes a branch; a tag is not one. The stopped run
may have written a file of the tag that your branch does not have. Look at what is `untracked` first (`prikk worktree-status`): a file the tag brought is one `commit` would record as yours. In 0.72.0 and before the way out is:

1. Run `prikk worktree-status` and look at what is `untracked`. A file the tag brought is one `commit` would record as yours: delete it, or
   keep it on purpose.
2. Empty the marker: make `.prikk/worktree.marker` a file of 0 bytes (`: > .prikk/worktree.marker`). Do not delete it.
3. Run `prikk branch switch <your branch>` (`prikk status` names it). `commit`, `seal`, `branch switch` and `verify` then work.

To read the files of a tag, use `prikk extract --ref tags/<name> <new directory>`: it writes into a directory that does not exist yet and
touches no worktree. Where the message names a branch, run the command it names: this way out is not for it, and the marker protects your work.

**The other cases:**

- **The marker names no target** (the same crash tore it): the commands named are the current branch's; both write its files again and
  clear the marker.
- **A marker left by an older prikk** names the non-delete checkout even where `--patch-materialize-delete` was stopped. Where that command
  refuses naming [files it would leave](#error-precondition-not-met-refusing-to-materialize-ref-does-not-have-n-files-this-worktree-was-last-written-with-and-this-checkout-would-leave-them-for-a-later-commit-to-record-path-),
  run the `branch switch` or the `--patch-materialize-delete` that refusal names.
- **A stopped `sync seal` onto the current branch** leaves the same marker. Run the same `sync seal` again, after `prikk unlock` for the
  lock it left ([Sync](sync.md)).
- **The current branch has no published history yet** (a first `bundle import --adopt`, `sync seal` or `branch create … --from` onto it, or an
  `archive import --adopt` that an older prikk cancelled, stopped). `commit`, `status` and `doctor` name `prikk branch switch <current branch>`.
  Where nothing was published, the switch says so, clears the marker and writes no file: run the stopped command again.
- A file `<name>.tmp.<pid>.<16 hex digits>.<32 hex digits>` beside a file the run was writing is prikk's own: see the next entry.

### `error: precondition not met: refusing to commit: <path> is a temporary file … while writing <name>; delete it, or rename it if it is yours (nothing was written)`

prikk writes a worktree file through a temporary beside it, named `<name>.tmp.<pid>.<16 hex digits>.<32 hex digits>`, and a kill inside
that write leaves it. `commit` records nothing while a new file of that shape, or of the shape without the 16 hex digits, is there.
- **Run the stopped command again.** When it writes `<name>` it removes a temporary of that shape beside it that holds the start of what it
  is writing (an empty one included), and says how many. It never removes a file your history tracks.
- **One that is left** holds other bytes, or no later run wrote `<name>`. Delete it, or rename it if it is yours.

A temporary an older prikk committed as a new file is tracked; `prikk uncommit <patch-id>` takes it out while that commit is queued
([what older releases left](../reference/release-compatibility.md#what-older-releases-left)).

## Branches and refs

### `error: precondition not met: --target names a tag (tags/<t>); pass the block id it points at, or a branch ref`

A tag points at a block, never at a tag. `prikk tag list` shows each tag's block. `prikk branch create --from` does accept a tag and
starts at the block it names ([both](../reference/commands/branches.md#what---from-and---target-accept)).

### `error: precondition not met: ref <ref> does not exist in this repository`

The ref is not there: usually a typo, or a branch not created yet (`prikk branch list --all` shows what exists). Before its first `seal`,
the current branch (`prikk status` names it) gets this message from `branch create --from`, `tag create --target`, `bundle export --ref` and
`checkout --patch-plan`; `log`, `tree`, `cat`, `extract` and `branch switch` say it has no published history yet.

If the message goes on `; remotes/<ref> exists: received refs are read by …`, the name belongs to a received ref. Pass it as
`remotes/<ref>` to a command the message names; the next entry has the rest.

### `error: precondition not met: remotes/<ref> is a received ref, and this command does not accept received refs; …`

Received refs (`remotes/…`, from `prikk bundle import` or `prikk sync accept`) are pointers this repository has not adopted. The message
names the commands that read them. `checkout`, `inverse-plan`, `rollback-preview`, `bundle export`, `branch create --from` and
`tag create --target` do not accept one. For a received branch the message ends with the way to work on it, chosen by whether the local
branch of the same name exists:
- it exists: ``taken into heads/<name> by `prikk merge --allow-no-audit --into heads/<name> --from remotes/heads/<name>` (it finds the baseline itself: the newest block that both … reach)``,
  the whole command, which runs as printed ([Merging](merge.md) says how the baseline is found);
- it does not: ``heads/<name> does not exist here, so `prikk bundle import --input <the bundle that carried it> --adopt` (or …) makes it
  a local branch``. That import needs the sealing key and your own maintainer key adopted here; when one is missing it refuses, or lands
  under `remotes/` again, and says which `prikk trust maintainer add` to run
  ([A delivery that is not adopted](../reference/commands/share.md#a-delivery-that-is-not-adopted)).

A received tag gets neither.

### `error: invalid name: ref <name> is not a local branch ref; expected heads/<name>`

A bare name (`topic`) where prikk takes a full ref. `branch create`, `branch close`, `tag create` and every `--ref` take the full form:
write `heads/topic` (or `tags/<name>`; [why](faq.md#why-is-it-headstopic-and-not-topic)). A `--ref` that is neither a ref name nor a block id reads
`log --ref "<name>" is neither a ref name (heads/…, tags/… or remotes/…) nor a block id …`.

### ``error: precondition not met: heads/<name> does not exist; run `prikk branch create heads/<name>` first``

`prikk branch switch` moves only to a branch that exists: create it from the branch you are on with `prikk branch create heads/<name>`,
then switch. Where `create` would not work, the message says why and what to run instead:
- **`heads/<name> has queued commits and no published history yet`**: you committed to it and have not sealed. Run the `prikk seal
  --allow-no-audit --ref heads/<name>` it names, then switch.
- **`… and nothing is published to create it from; the queued commits belong to <ref>`**: run that ref's seal, then switch to it.
- **`… and the current branch <ref> is closed`**: `create` without `--from` has nowhere to start. Switch to an open branch, or `prikk branch
  reopen` the closed one.
- **`… and the current branch <ref> has no published history to create it from`**: run `prikk branch create heads/<name> --from <published
  branch>`, then switch.
- **`… and the current branch cannot be resolved`**: fix the pointer first
  ([below](#error-precondition-not-met-prikkcurrent-branch-names-ref-which-does-not-exist-)).

### ``error: precondition not met: heads/<name> is closed; `prikk branch reopen heads/<name>` opens it again``

The branch was closed with `prikk branch close`, and the command would extend it (`seal`, `merge --into`, `sync seal`, `commit` onto the
current branch or with `--ref`, `rollback-draft --append-inverse`, `branch create` over the name). Nothing was queued or moved. Run `prikk branch reopen heads/<name>` and
the command again, or put the work on another branch (where the closed branch is the current one, the message names the way). A command
that only reads still reads a closed branch.

`branch reopen` refuses (`cannot reopen <ref>: its history holds records this repository does not trust`) where a block in the branch's
history was sealed by a signer removed from the trust store: the repository's trust decision, not damage ([the ways out](#error-cannot-reopen-ref-its-history-holds-records-this-repository-does-not-trust-n-findings-the-first-finding-code--ways-out-)).

### ``error: precondition not met: the active WAL holds unsealed work for <ref>; seal it (`prikk seal --allow-no-audit --ref <ref>`) before switching to <ref>``

Unsealed work belongs to the branch it was committed on, and a switch would leave it behind. Run the seal the message names, then switch.
`merge --into`, `branch create --from`, `archive import --adopt` and `bundle import --adopt` say the same where they would move a branch that
holds unsealed work ([the rule](../reference/commands/record.md#queued-work-and-the-commands-that-move-a-ref)).

### `error: precondition not met: refusing to switch to <ref>: its queue holds <n> commit(s) that change <paths>, which the switch would overwrite or delete on disk (nothing was written); …`

You committed onto `<ref>` from another branch (`prikk commit --ref <ref>`) and have not sealed. The switch would write `<ref>`'s sealed
files over files you hold. The message names two ways out:
- `prikk seal --allow-no-audit --ref <ref>` publishes the commits and keeps your files; then switch.
- `prikk uncommit <patch-id>` takes the newest commit back out of the queue and leaves your files; the switch then needs a worktree clean
  against the branch you are on. Where a switch or checkout was interrupted, `uncommit` refuses and the message names `seal` alone.

`merge --into` the current branch, `archive import --adopt`, `bundle import --adopt` and `branch create` of the current branch refuse the same
way: ``refusing: <ref>'s queue holds <n> commit(s) that change <paths>, which <action> would overwrite or delete on disk``. After the seal they
write the branch without the queued files; read them from `<ref>` (`prikk cat --path <file> --ref <ref>`)
([the rule](../reference/commands/record.md#a-switch-never-changes-a-path-the-targets-own-queue-holds)).

### `error: precondition not met: .prikk/current-branch names <ref>, which does not exist; …`

A command given no `--ref` uses the current branch, and `.prikk/current-branch` names one that is not there. Where the file does not hold
exactly one `heads/<name>` line and a newline, the message reads `.prikk/current-branch is malformed (<why>); …`. Nothing is damaged:
`prikk doctor` warns `PRIKK-DOCTOR-CURRENT-BRANCH`, `prikk verify` warns `current-branch pointer could not be resolved`, neither fails, and
every command works with `--ref` given.

Run `prikk branch switch heads/<name>` to a branch that exists and is open; where none is, `prikk branch create heads/<new> --from
heads/<name>` makes one. Over a pointer it cannot read, the switch takes the files the worktree's record names as the ones being left:
it removes those the target lacks, replaces those it has differently, restores a missing one, and refuses where you changed one (move it
aside and switch again). With no record, it writes what is absent and deletes nothing: read
`prikk worktree-status` before your next commit
([the rule](../reference/commands/record.md#over-a-current-branch-pointer-that-does-not-resolve)).

**In a repository with nothing published yet** (no sealed branch), the message names the way out that applies:
- **Nothing queued, or the queue is `heads/main`'s:** `prikk branch switch heads/main` writes the pointer and says ``the previous current
  branch could not be resolved; `.prikk/current-branch` now names heads/main``. Where the message names `prikk seal --allow-no-audit --ref
  heads/main` first, run that first.
- **The queue belongs to another ref:** run the `prikk seal --allow-no-audit --ref <ref>` and `prikk branch switch <ref>` it names. The
  seal needs an adopted maintainer key ([Setup and keys](#setup-and-keys)).
- **The queue is damaged or has lost its owner:** the message names the repair first (`prikk doctor --repair-wal-tail`, `prikk doctor
  --discard-damaged-commits` or `prikk doctor --restore-queue-target --ref <ref>`), then the switch.
- **No command repairs the queue:** the message says so. First, while the sealed history reads, make a bundle of each branch (`prikk bundle export --ref <branch> --output <file>`;
  `prikk branch list` names the branches). Then keep the directory, run `prikk setup <new-dir>`, bring each bundle in with `prikk bundle import --input <file> --adopt`, copy
  your files there and commit them again; the queued commits are not carried. `prikk archive export` refuses over a damaged queue and names the same steps.
- **A switch marked interrupted:** the switch the message names finishes it.

`prikk init` run again also completes an empty pointer in a repository with nothing published.

### `warning [PRIKK-DOCTOR-CURRENT-BRANCH]: the current branch <ref> is closed`

`verify` says the same, as ``warning: the current branch <ref> is closed: every command reads <ref>, and `commit`, `seal` and
`rollback-draft --append-inverse` refuse to write to it: …``. To write, run `prikk branch switch heads/<name>` to an open branch (`prikk branch
list` shows them), or `prikk branch reopen <ref>`.

### ``error: <block id> is a block id, and a block is not a ref: it has no positions; …``

`prikk log --positions` lists the states a ref held, and a block is no ref, so it holds none. Without `--positions`, `prikk log --ref <block id>`
lists the history behind the block, from it along the mainline to the root. To read what a block holds, use `prikk show <block id>`,
`prikk tree --ref <block id>` or `prikk cat --ref <block id>`. A block id that names nothing here reads `block <id> is not in this repository`.

### `error: active WAL has no patch records to seal`

Nothing is queued: everything committed is already published. Commit something first. Nothing was written.

## History and integrity

Under each finding it fails on, `prikk verify` prints a line `way out [<finding>]: …`, and `prikk doctor` prints the same sentence as the
recommendation. It is one of:
- a command that clears the finding, after which `verify` exits `0`;
- the sound-copy sequence, for damage no command repairs in place ([Backup and Restore](backup-restore.md#restore));
- a statement that no command repairs it in place, followed by the sound copy (it says so where a command that looks relevant refuses).

Every `doctor` code is in the [Doctor Issue Catalog](../reference/integrity-recovery.md#doctor-issue-catalog). The sections below are the
messages a command prints on its own.

### ``the imported history did not replay cleanly at block <id>; run `prikk verify` ``

An adopting import (`archive import --adopt`, `bundle import --adopt`) prints this on stderr after its report, and exits `0`. The branch
is published and the objects are stored. The replay of the adopted history found a block whose state root is not the one it signs, or a
block it could not read. The blocks before it are confirmed; it and everything after it are not. Run `prikk verify`: it names the block and
the cause. Then import again from a source with a good copy, or restore a backup ([Backup and Restore](backup-restore.md)).

A first adoption of a history that does not replay is refused before the first write (`delivered-history-fails-verify`, exit `1`):
`bundle import --adopt` of a branch new here, `archive import --adopt` of a ref new here and `merge` of a received branch ([way
out](../reference/commands/share.md#what-bundle-refuses)). This message is what is left for a history the replay finds after it was
adopted (a resumed archive import, say). The same import **without `--adopt`** brings the history as a received branch: `verify` says
*note: received history block … does not replay* and exits `0`; `prikk cat --ref remotes/<ref> --path <file>` and `prikk extract --ref
remotes/<ref> <dir>` read its files; `prikk received remove remotes/<ref>` forgets the ref.

Two plain imports leave `verify` failing:
- **No maintainer key is adopted** (the repository was made by `prikk init`, not `prikk setup`): `verify` exits `1` after any plain import
  (`PRIKK-TRUST-POLICY-INVALID`). The import says so; `prikk trust maintainer add` ends it ([Backup and Restore](backup-restore.md#restore)).
- **The archive comes from a repository that had lost a blob its history needs** (`archive export` said `not filtered: … is named and not
  held`; `archive verify` exits `0`, because it judges what the archive holds): a plain `archive import` of it exits `0`, `verify` exits
  `1`, and `prikk received remove` does not end it. Importing a sound bundle or archive of the same history does. `--adopt` refuses it
  before the first write.

### ``error: integrity error: the history does not replay cleanly at block <id> (<reason>); run `prikk verify` ``

A `commit` that edits a text file needed the history behind it, and a block on that history does not replay to the state root it signs.
The commit refused and recorded nothing; a commit that edits no existing text file is not affected. Run `prikk verify`, which names the
block and the cause, then restore a sound copy ([Backup and Restore](backup-restore.md#restore)).

### `error: integrity error: index entry for <id> resolves to an envelope with computed id <other>`

The object index points at the wrong record. The objects themselves are intact: every container holds whole, self-describing records. Run
`prikk doctor --repair-index`, which rebuilds the index from the containers and writes no container byte, then `prikk verify`.

### `error: integrity error: active WAL has a damaged record (damaged record at byte offset <n>; <k> sound record(s) follow it); …`

A record in the queue of unsealed commits is damaged, and sound records follow it. This is not a torn tail, so `prikk doctor
--repair-wal-tail` does not apply. Copy `.prikk/active/` somewhere safe first: the sound records can still be read. `verify` also prints
the finding that applies, with its way out:
- a damaged record that was acknowledged: `prikk doctor --discard-damaged-commits --plan-only`, then the same command without
  `--plan-only`;
- an earlier record that does not match the commit you were told had succeeded (``a record before the last acknowledged one … does
  not match the queued commit you were told had succeeded``): no command repairs it in place. Restore a sound copy.

Only sealed history travels in a backup: a commit still in the queue is made again there.

### `error: a queued commit you were told had succeeded disagrees with the WAL in a way the WAL's own sound prefix cannot explain`

The last queued commit, which `commit` reported as recorded, is damaged: a changed byte, not an interrupted write. `verify` adds
`acknowledged commits: sequence <n> is damaged`, and `doctor` reports `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE`.
`--repair-wal-tail` skips this session. Run:

```sh
prikk doctor --discard-damaged-commits --plan-only
prikk doctor --discard-damaged-commits
```

It saves the removed bytes to the recovery log, removes the commit, and `verify` exits `0`. The plan says `this content may still be in
your working tree`: commit it again from there. `prikk doctor --recovery-list` shows the saved run, and `prikk doctor --recovery-restore
<run id>` undoes it. Where only the acknowledgment record is damaged and the queue is sound, `doctor` warns
`PRIKK-DOCTOR-COMMIT-WITNESS-DAMAGED`, and `prikk doctor --repair-tails` writes it again from the queue.

### `warning [PRIKK-DOCTOR-WAL-TRAILING-PARTIAL]: active WAL has <n> trailing byte(s) that look like an incomplete final record`

An interrupted commit left an incomplete last record: a torn tail. `verify` says `trailing partial WAL bytes: <n>` and exits `0`; the
interrupted commit was never reported as recorded. `prikk doctor --repair-wal-tail` removes the bytes, saving them to the recovery log
first.

### ``error: <n> queued commit(s) have lost the record of which branch they belong to. … Check with: `prikk doctor --restore-queue-target --ref <ref> --plan-only` ``

`.prikk/active/default/ref-name`, which names the branch the queued commits belong to, is empty or disagrees with the session's own commit
record. The commits are intact. `commit`, `seal` and `rollback-draft` refuse, `status` shows `queued patches: <n> targeting <missing
metadata>`, and `verify` and `doctor` exit `1`. The message names the branch the session's commit record names (`This session's own commit
record names <ref>`) or, where that record is gone, your current branch (`Your current branch is <ref>`).

```sh
prikk doctor --restore-queue-target --ref <ref> --plan-only
prikk doctor --restore-queue-target --ref <ref>
prikk seal --allow-no-audit
```

The plan lists each queued commit by its message and paths. The branch always comes from you: `--ref` must match a readable commit record.
Without one, it must be your current branch, unless you pass `--not-current-branch` (for commits made with `commit --ref <other>`, the
refusal names both branches; a closed current branch, or one that cannot be read, needs the flag too). A restore is final: a second one
refuses. To undo a wrong one, run `prikk doctor --recovery-restore <run id>`. If a stopped run left its lock, `prikk unlock` lists it
([Locks and crashes](#locks-and-crashes)). See [Active Ref Metadata](../reference/durability-recovery.md#active-ref-metadata).

### `error: integrity error: the <file> has an incomplete tail at byte offset <n> (<m> byte(s) follow); …`

The file's last append was interrupted. The command refused before it wrote anything, its own objects included. `prikk verify` reports
the same tail as a warning and exits `0`.

Run `prikk doctor --repair-tails` (`--plan-only` first shows what it would cut). It removes the incomplete bytes under the file's own
lock, saving them to the recovery log first, and `verify` exits `0`. Then run the command again. A command that would append nothing
(adopting a key already adopted, a commit by an author key already recorded) is not refused.

**Where the file is the ref log and `verify` names `prikk ref complete <ref>` or `prikk seal`,** a publication stopped: that command removes the incomplete end itself, and `--repair-tails` refuses until it has run:
[After a command that writes a branch was stopped](#after-a-command-that-writes-a-branch-was-stopped) says what to run.

Each file is refused by the commands that would append to it:

| `<file>` | Refused by |
|---|---|
| `ref pointer index` | `seal`, `branch create`, `tag create`, `merge`, `sync seal`, an import with `--adopt`, `compact --pointer-index` |
| `ref log` | `seal`, `branch create`, `tag create`, `sync seal`, an import with `--adopt` and the other commands that publish a ref |
| `ref pointer index's generation log`, and those of the received index and trust policy container | `compact` of that container |
| `trust key container`, `trust policy container` | `trust maintainer add` and `remove`, where they would append (format 8 and below) |
| `trust chain`, `trust witness`, `trust anchor` | a trust change in a repository of format 9 or above (`trust maintainer add`, `remove` and `retire`); the message ends `which truncates it (nothing was applied)` |
| `author key container` | a commit, rollback draft, `bundle import` or `sync accept` by an author key not yet recorded here |
| `received index` (also named `received-ref index`: one file) | `bundle import`, `received remove`, `compact --received-index` |

The log of work taken back is in [Sync and bundles](#sync-and-bundles). A tail in an object container is reported, not repaired.

### ``error: integrity error: ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index` ``

A record inside the pointer index, or in its generation log, is damaged: sound bytes follow it, or a complete record fails its check. The
same sentence answers where the pointer index holds no record of a ref (or of any ref) and the ref log holds one: an index emptied or cut to
nothing is never read as an empty history, by `log`, `branch list`, `tag list`, `status`, `sync summary` or any other command that resolves a
ref. Every such command refuses, and `doctor` reports `PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE` for a damaged record. Run the two commands
the message names: the rebuild derives the index from the ref log and reads neither slot. Then `verify` exits `0`.

The plan and the run say what they leave out: `1 damaged record(s) of the old pointer index (at byte offset <n>) … left out of the new index;
the old index is kept in the recovery log`. Where the newest record of the slot is damaged (a publication that stopped before the ref log may
have written it), the plan adds that a block of such a publication is on no branch afterwards: `verify` then says `is reached by nothing`,
`prikk extract --ref <block id> <new directory>` writes its files, and a `commit` that refuses beside it names `prikk branch switch <branch>`.

### ``error: integrity error: <container> has a damaged entry; no repair exists -- preserve the repository; the way out is a copy of this repository's own `.prikk/` directory from a backup taken before the damage``

A record inside the author key container (`author key container`), the trust key container (`trust key container`), the trust policy
container (`trust policy container`) or the received-ref index (`received-ref index`, the file the table above calls `received index`) is
damaged. These files cannot be derived from anything else in the repository, so no command repairs them, and `--repair-tails` refuses
interior damage. For the trust policy container a read of the policy itself says `trust policy container has a damaged snapshot; …`, and
ends `then re-apply every trust change made since that backup`.

Keep the repository as it is and copy the whole `.prikk/` directory back from a backup taken before the damage: the whole directory, not
one file, because the two slots and their generation log are one set. For the trust policy, re-apply every trust change made after the
backup. Where there is no backup, the sentence names a new repository:

| damaged | the new repository |
|---|---|
| author key container | one that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`), then `prikk archive import <archive> --adopt` of an earlier archive |
| trust key container, trust policy container | `prikk init`, then `prikk trust import` of a `prikk trust export` file taken before the damage, then `prikk archive import <archive> --adopt` (an archive carries no trust record, so it cannot bring the trust back alone) |

**Trust first, then `--adopt`, and not a plain `archive import`:** a plain import puts the history beside the branch (`remotes/heads/main`)
and leaves `heads/main` empty, and `--adopt` into a repository that trusts no maintainer ends at `verify` exit `1`.

### `warning: the <container>'s generation log names no live slot; slot <a|b> was deduced from the entries (…); …`

The record of which slot of a compacting container is live is lost: the log was deleted, or partly restored from a backup. Commands read the
slot the entries show to be live, so nothing refuses. The warning names the way out:
- **For the ref pointer index:** `prikk doctor --rebuild-pointer-index --plan-only`, then the real run. `prikk compact --pointer-index`
  refuses in this state.
- **For the received index and the trust policy container:** `prikk compact --received-index` or `prikk compact --trust-policy`. It saves
  what it overwrites as one recovery run, then writes a new generation record.

### `error: ambiguous generation log: <container>'s generation log is lost, and its two slots fit two different histories; …`

As above, but the two slots cannot decide: two different histories leave the same slot files. Nothing is corrupt. `doctor` reports
`PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS`. The message names the way out:
- **For the ref pointer index:** the rebuild, as above.
- **For the received index and the trust policy container:** `prikk compact --received-index --keep-slot a|b --plan-only` (or
  `--trust-policy`) prints what each slot holds (for the trust policy, the keys one slot trusts and the other does not), and you choose.
  The real run saves what it overwrites first. Where the chosen slot does not decode, `--keep-slot` refuses, and a backup of the whole
  `.prikk/` directory is the way out.

### ``error: integrity error: the ref pointer index's live slot is not recorded; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index` first``

`prikk doctor --recovery-restore` would restore a file of the pointer index or the ref log while the pointer index's generation log names no
live slot. A restore does not deduce. Run the rebuild the message names, then the restore again.

### ``error: … the bytes after byte offset <n> look like many frame headers; …``

A frame failed, and the search for a sound frame later in the file stopped after reading eight times the file's size. prikk treats this as
damage, not a torn tail, so the tail repairs refuse it. An interrupted write does not produce it.
- **In the queue:** `prikk doctor --discard-damaged-commits --plan-only` shows whether the damaged record is a commit it can remove. Where it
  refuses, restore a sound copy.
- **In the pointer index:** `prikk doctor --rebuild-pointer-index`.
- **In an object container or the ref log:** no command repairs it. If `doctor` reports only an unreferenced remnant, nothing needs the
  frame; otherwise restore a sound copy.

### `error: integrity error: object <id> references missing <role> <id>`

A stored object that committed state reaches names another object that is not there. An interrupted `bundle import` or `sync accept` by an
older prikk leaves this. The message varies with what is missing, for example `snapshot of Block <id> names Blob <id> for <path>, which is
missing` or `lifecycle replay: blob <id> required for a state effect is missing`. Run the same `bundle import` again, with the same
bundle: objects are content-addressed, so it writes only what is missing. `doctor`'s repairs do not clear this.

### `warning: object <id> references missing <role> <id> -- re-run the import if you still have the bundle; otherwise it is harmless`

The same dangling reference, from an object nothing committed reaches: an unreferenced remnant (`PRIKK-DOCTOR-UNREFERENCED-REMNANT`).
`verify` exits `0`, and nothing needs to be done. Re-running the import makes it whole. Reachability is computed afresh on every run, so a
remnant that something later reaches becomes the error above.

### `unreached content: <n> object(s) (<p> patch(es), <b> blob(s)[, <t> tag(s)]) that nothing reaches -- …`

`verify` prints this, and `doctor` as `info [PRIKK-DOCTOR-UNREACHED-CONTENT]`. Patches, blobs or tags that no ref, queued commit or pending
patch reaches: what `prikk uncommit`, `received remove`, a rolled-back block, discarded commits, or a refused or interrupted import leave.
Nothing was published under them. It is a count, `verify` exits `0`, and nothing is wrong. Committing the same file again reuses its
blob. `prikk verify --format json` lists each under `unreached_objects`. A block or ref-state that nothing reaches has its own `warning:`
line.

### `warning: patch <id>: a path in it is outside what this version …; nothing this archive carries reaches it …`

`archive verify` found a patch whose path this version refuses, and no ref the archive carries reaches it. The archive is consistent:
`archive import` accepts it, and the receiving repository's `verify` passes. Where a carried ref does reach such a patch, `archive verify`
and `archive import` refuse the archive and name the path. Read that history with the prikk that wrote it.

### ``warning: the snapshot of Block <block> failed validation (…); this report replayed the whole history instead -- run `prikk verify` ``

A read-only report (`checkout --patch-plan`, `diff --from` or `tree`, for example) found a snapshot that fails validation, and replayed the
whole history instead, so its output is what it would have been with no snapshot. A snapshot that fails is damaged or was tampered with.
Run `prikk verify`, which names the block and the finding.

Two other sentences say the same of a command that used the snapshot for something else, and both end ``-- run `prikk verify` ``:
- ``warning: the verified snapshot of Block <block> could not supply a file's text (…); this command replayed the whole history instead``
  (`commit`, `worktree-status`, `merge-evidence` and `diff`, for example);
- ``warning: the recorded snapshot of Block <block> was not used as an anchor (…); this command derived its state from the whole history instead``
  (`seal`, `merge`, `sync seal` and a write to the worktree, for example).

### `error: precondition not met: no object <id> in the object store or the active WAL; …`

`prikk show` was given an id that names nothing here: usually a typo, or an id from another repository. `prikk log` lists sealed ids, and
`prikk status --format json` queued ones.

## Trust

What each trust word means (adopt, remove, retire, rotate), and why a removed key stops what it signed, is in the [Trust and Threat
Model](../reference/trust-threat-model.md). The refusals of the `trust` commands are in [What `trust` refuses](../reference/commands/trust.md#what-trust-refuses). The adoption refusals at setup are under [Setup and keys](#setup-and-keys).

### `error: precondition not met: cannot <command>: the history of <ref> holds records this repository does not trust (<n> finding(s); the first, <finding code>: …). Ways out: …`

`seal`, `sync seal`, `merge`, `branch create`, `tag create` and `sync adopt-tag` build only on history this repository trusts. Nothing was
written. Usually a key that signed the history was removed (`prikk trust maintainer remove`). The message gives the ways out for the first
finding's kind, in the order that works:
- **The key was removed by mistake, or its holder left:** add it back with its original public key (`prikk trust maintainer add`), then
  `prikk trust maintainer retire` it, then run the command again. A retired key's earlier work keeps verifying, and what it signs next is refused.
  If `add` refuses because the key was retired under another id, take the way for a compromised key.
- **A repository with no trust chain** (`prikk format show` prints 8 or lower): `retire` needs `prikk format upgrade` first, which refuses
  while `prikk verify` fails. The message names the order: add the key back, `prikk format upgrade`, retire the key, run the command again.
- **The key was compromised:** do not add it back. Start a new branch from the block the message names, the newest one whose whole history
  this repository trusts: `prikk branch create heads/<new> --from <block>`, then `prikk branch switch heads/<new>`. Where no such block
  exists, the message says so and names no command.
- **A key that signed past its retirement point** (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`): a retirement is not undone. Start a new branch
  as for a compromised key ([below](#prikk-trust-signed-after-retirement-a-key-signed-after-its-point)).
- **A record nobody signed** (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`; the ways out begin *the record carries no maintainer signature, so no change of keys makes it count*): see
  [*nobody signed this record*](#way-out-a-stored-record-carries-no-maintainer-signature-nobody-signed-this-record--verify-doctor-prikk-trust-publication-untrusted).
  The finding's own words, *has no trusted MAINTAINER signature*, are also what a removed key's record says, which the first way answers.

If `seal` refused and you start a new branch, your queued commits belong to the old one, and `branch switch` refuses to leave them
(*the active WAL holds unsealed work for \<ref\>; seal it … before switching*; `seal` is refused too). Take them back first with
`prikk uncommit <patch-id>`, newest first (`prikk status --format json` lists them), then switch and commit again. Your files stay.

A write that has to judge the whole history again, after the trusted keys changed or an upgrade, first prints `note: judging the whole
history this write builds on (…); the time grows with the number of blocks and with the number of key retirements`. It is not an error, and it gives no rate ([the cache](../reference/trust-threat-model.md#nothing-is-built-on-distrusted-history)).

### `error: cannot reopen <ref>: its history holds records this repository does not trust (<n> finding(s); the first, <finding code>: …). Ways out: …`

`prikk branch reopen` judges the branch's whole history the way `prikk verify` does. Nothing was written. The ways out are the previous
entry's, by the first finding's kind:
- `PRIKK-TRUST-PUBLICATION-UNTRUSTED`, from a removed key: add it back and retire it, then run `prikk branch reopen <ref>` again. For a
  compromised key, leave the branch closed and start a new one from the block the message names.
- `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`: start a new branch from the point's block and close the stopped one ([below](#prikk-trust-signed-after-retirement-a-key-signed-after-its-point)).
- `PRIKK-TRUST-PUBLICATION-UNTRUSTED` on a record with no maintainer signature, or `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE` (the
  record was damaged or altered): restore `.prikk/` from a sound copy, or start a new branch.

### Moving a retired key's point earlier is refused

`prikk trust maintainer retire --key-id K --at <ref>=<block>` of a key that is retired already moves its point earlier ([how](../reference/commands/trust.md#moving-a-retired-keys-point-earlier)). Its refusals are the next entries, each under its message, and none wrote anything. **It is one walk:** retire at the earlier point (the upgrade first, if the repository is at format 9 or 10), then the way on once, from the new point. The way on is not needed before the upgrade, and the point K had meanwhile is not the one to walk from.

### The repository must be upgraded before a retired key's point can move earlier

The message is *moving a retired key's point earlier needs repository format 11: `prikk format upgrade --to 11` …*: the repository is at format 9 or 10. Run
`prikk format upgrade --to 11`, then the `retire --at` again. The upgrade is not refused for findings of what keys signed, so a repository whose `verify` fails for the theft you are containing can be upgraded and the point moved. It still refuses a damaged or newer chain, a lost marker, and damage in objects or refs: `prikk verify` says which ([`--to 11`](../reference/commands/repair.md#--to-11)). **A prikk that does not know format 11 then cannot open the repository** and
says `unsupported format version: 11`: upgrade that prikk, do not restore a copy.

### `cannot move K's point to the place --at names: it is not before the point K has now`

A point only moves earlier. `prikk trust maintainer list --format json` holds the point K has now, as `tip_block` under `point` of K's `retire` or `move-earlier` entry in `chain`. Name a block of the same ref that comes before it, and only refs the present point names. (`nothing to do: K's point is already where --at names it`, exit `0`, is not a refusal: there is nothing to move.)

### ***cannot retire K: K was already retired by transition N, and retire without --at …***

A retired key has a point already; `--at` names an earlier one (after `prikk format upgrade --to 11`, where the repository is at format 10). The same `retire` command again (the same `--reason`, if it had one), when its record is the newest trust record, is not refused: it writes nothing and prints `retired maintainer key` again, with the same trust tip. `remove` of a retired key is refused for the same reason (*cannot remove K: K was retired by transition N …*) and names `--at`.

### `cannot adopt K: this public key is adopted as <id>, and K was removed earlier`

`add`, `rotate --to` and `trust apply` of a statement of either id are refused: one public key is adopted under one key id, so the removed id cannot be added back while another id holds the key. Only a repository made by an older prikk can be in this state. `retire` or `remove` the id that holds the key first (what that id signed stops verifying, which the plan says), then add the removed one.

### ***this repository's trust chain holds a record kind this prikk does not know (…): it was written by a newer prikk; upgrade prikk before restoring or changing anything here***

`verify` and `doctor` print `PRIKK-TRUST-CHAIN-NEWER` (exit `1`). The repository is not damaged. Use a prikk that knows the record ([release compatibility](../reference/release-compatibility.md)); a restore from a copy would throw away sound work. A marker above the newest format has no code and reads *unsupported format version: 13; this repository may have been written by a newer prikk …*, with the same way out.

### `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`: a key signed after its point

`prikk verify` fails for a ref whose history passes through an object K signed after its point (*… is signed by K, which was retired at transition N …, and the point does not reach it, so the signature does not count*), also after a move of the point. The way on is **in place**, and nothing re-signs history:
1. `prikk branch create heads/<new> --from <the point's block>`, under an adopted key.
2. `prikk branch close <ref>` for each ref that holds the stopped work.
3. `prikk diff --from <the point's block> --to <the old tip>` reads what came after the point.

Commit on the new branch only what you trust: a change made in a stopped block (a thief's, if the key was stolen) is not on the new branch unless you commit it. `verify` then lists the closed refs as *set aside* ([below](#set-aside-prikk-trust-closed-branch-set-aside-kind-id-signed-by-key-id-which-does-not-count-here-is-reached-only-by-closed-branches-ref-set-aside-still-readable--writers-refuse-to-build-on-it)).

### `PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD`, or *… is not held here, so it cannot be ruled out that the point reaches it* (or *this repository does not hold … which the point names*)

A key was **retired** at a point, and this repository does not hold everything the point names. **Nothing is damaged, and the finding is not that the key signed after its point:** whether the point reaches the object is not known here, and the signature does not count until it is. The finding names the ref that is not held, with its block (*heads/wip at \<block\> is not held here*). A retirement names every local branch of the repository that retired the key, so a private branch you are never given is ordinary.

Two ways on, in this order:
1. **If you are to have that branch** (or the trust record came before the history): import a delivery that holds it, from whoever sent you the trust record or anyone who holds that history: `prikk bundle import --input <file> --adopt` (made with `--with-ref-log` where this repository has no key of its own) or `prikk archive import <file> --adopt`. No key of yours is needed, and `prikk verify` then judges the object again. When none of the point's refs is held, this is the whole answer.
2. **If it is not a branch you are given, or whoever retired the key says so,** treat the object as signed after the retirement: the way on of [`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`](#prikk-trust-signed-after-retirement-a-key-signed-after-its-point). Do not wait for a delivery that will not come: the object stays refused until you do one of the two.

Where every ref of the point is held and the point does not reach the object, the finding is `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`. For history that only `remotes/…` reaches, `verify` prints the same words as an `info` line (`PRIKK-TRUST-RECEIVED-UNADOPTED`, exit `0`), and `prikk received remove <ref>` forgets it.

### `way out [a publication's signing key is not adopted]: adopt the key that signed it …` (`verify`, `doctor`: `PRIKK-TRUST-PUBLICATION-UNTRUSTED`)

A record is signed by a key this repository does not adopt, or has removed. Run the sentence's `prikk trust maintainer add --key-id <id>
--public-key <hex>`, then `prikk verify` again: a removed key stops counting for everything it signed, and adding it back with its
original public key restores it. If the key was stolen, do not add it back ([the first entry](#error-precondition-not-met-cannot-command-the-history-of-ref-holds-records-this-repository-does-not-trust-n-findings-the-first-finding-code--ways-out-)). A key already adopted under another id signs as that id, and
a retired key is not adopted again (`prikk trust maintainer list` shows both). `doctor` does not adopt keys or repair signatures.

### `way out [a stored record carries no maintainer signature]: nobody signed this record …` (`verify`, `doctor`: `PRIKK-TRUST-PUBLICATION-UNTRUSTED`)

Nobody signed the record, so no key can be adopted that makes it count, and no `prikk trust` command changes that. `prikk bundle export` and
`prikk archive export` never write such a record: the file it came in was damaged, or was not made by prikk. What to do depends on what reaches
it:
- **Only a `remotes/…` ref reaches it:** `prikk received remove <ref>` ends the finding.
- **A local branch or tag reaches it:** `prikk branch close` does not end the finding. Restore `.prikk/` from a sound copy taken before the delivery.
- **To hold the real history:** make a new repository (`prikk init` in a new, empty directory), give it this repository's trust record (`prikk trust export <file>` here, `prikk trust import <file>` there), and bring a sound archive or bundle into it
  with `--adopt` (a bundle made with `prikk bundle export --with-ref-log`, where the new repository has no key of its own).

### `way out [the trust chain is damaged]: the trust chain is damaged, and nothing repairs it automatically …` (`PRIKK-TRUST-CHAIN-BROKEN`)

Repairing it would change what is trusted, so no command does, and every command that reads or writes the adopted set refuses until then. The way out is the sound-copy sequence ([Backup and Restore](backup-restore.md#restore)):
1. Start from a copy of this repository's own `.prikk/` taken before the damage.
2. Run `prikk verify` on that copy.
3. Re-apply the trust changes made after that copy with `prikk trust maintainer add --key-id <id> --public-key <hex>` and `prikk trust maintainer remove --key-id <id>`.

### `set-aside [PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE]: <kind> <id>, signed by <key id>, which does not count here, is reached only by closed branches (<ref>): set aside, still readable (…); writers refuse to build on it`

Not a failure in itself: a key you removed or retired signed records that only a closed branch holds. `prikk extract --ref <ref> <dir>`
reads its files, and nothing builds on it. If the key was removed by mistake, add it back and retire it; `prikk branch reopen` then works.
If `verify` fails on such a record instead, something open still reaches it: an open branch, a tag or a received ref (`prikk branch list
--all`, `prikk tag list`).

### `error: precondition not met: maintainer key id <id> is already adopted with a different public key. …`

`prikk trust maintainer add` refuses a second public key under an id already adopted. For a removed id the message reads *maintainer key id \<id\> is not
currently adopted (it was removed), but it stays bound to the public key it was first adopted with, …*: removing an id takes it out of
the adopted set, not out of the record of which key it belongs to. Re-adding the id with its original key works. For another key, its maintainer signs under a
distinct id and you adopt that id (`prikk key generate --out <path> --role maintainer` makes a key that has one). The refusal ids, and the other
direction (*cannot adopt \<id\>: this public key is already adopted, as \<holder\> …*, *… was retired as \<holder\> by transition N …*, *… was adopted as \<holder\> and removed …*), are in [What `trust` refuses](../reference/commands/trust.md#what-trust-refuses).

`prikk doctor` warns `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED` for a repository made by an older prikk that holds **one key under two ids**, one of which was retired or removed: *the key of X was retired by transition N, and it is still adopted as Y*. The key still seals as Y. The recommendation names the command that stops it (`retire --key-id Y`, or `remove --key-id Y`; `--plan-only` first): [the commands](../reference/commands/trust.md#keys-already-bound-to-an-id).

### `error: precondition not met: ref-state <id> carries a MAINTAINER signature by adopted key <id> that does not verify: … -- a forgery, or another maintainer using the same key id; …`

`bundle import` or `archive import` found a record signed under a key id you adopted (*by retired key \<id\>* where the key was retired), with a signature that key does not verify.
The delivery is forged, or its maintainer is someone else using the same id, most often a label such as the legacy `maintainer`. Nothing
was written. `prikk bundle preview` shows it first (*bundle import of this delivery would refuse: forged-publication-signature*, and the id `invalid`). If it is another
maintainer, they sign under a distinct id and you adopt that one.

### `way out [a publication signature did not verify]: a signature that does not verify cannot be answered by a key: …` (`verify`, `doctor`: `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`)

An object carries a MAINTAINER signature under a key id this repository adopted, or retired, and the signature does not verify against that key (*by adopted key \<id\>* or *by retired key \<id\>*). **No `prikk trust` command changes it**: adding a key does nothing for a key that is adopted
already, and a retired key is never adopted again. This prikk refuses such a delivery before its first write (`forged-publication-signature`, above), so a repository that holds one was written by an earlier prikk. Which way out is yours depends on what reaches the object (`prikk branch list --all` shows the `remotes/…` refs; if `verify` still exits `1` after the first way below, a local branch or tag reaches it):

- **Only a `remotes/…` ref reaches it:** `prikk received remove <ref>` ends the finding (`verify` exits `0`). The object stays stored, so **the repository still cannot take that history**: the honest archive or bundle imported here is accepted, its sound signature is dropped, and `verify` exits `1` again.
- **To hold the real history:** a new repository with this repository's trust record and a sound archive or bundle, as under [*nobody signed this record*](#way-out-a-stored-record-carries-no-maintainer-signature-nobody-signed-this-record--verify-doctor-prikk-trust-publication-untrusted). `verify` exits `0` and the branch is local.
- **A local branch or tag reaches it:** restore `.prikk/` from a copy taken before the delivery that brought it ([Backup and Restore](backup-restore.md)).

### `error: precondition not met: <type> <id> would carry at least 5 counted signatures, above the limit of 4 per object …`

An import or accept would put more than four counted signatures on one object (`archive import --adopt` also counts the `RefUpdate`s of the ref log it republishes). It is refused whole, and nothing is written. A MAINTAINER
signature by a key adopted here is not counted, so the limit applies only to signatures this repository has no reason to trust. Ask the
sender which signatures the object should carry.

### `warning:` the trust chain's anchor (`.prikk/anchor/trust.container`) is held to the chain and never added to

The message is *warning: this format-9 repository holds the trust chain's anchor (.prikk/anchor/trust.container), which format 9 holds the chain to and never adds to: run `prikk format upgrade` …*. `doctor` reports it as `PRIKK-DOCTOR-ANCHOR-NOT-READ`. Both exit as they would without it. The marker says 9, the anchor is there, and the
chain agrees with it, but format 9 never extends the anchor, so what is appended from here on is not covered. Either a `format upgrade` to 10 stopped before it wrote the marker, or the marker was written back to 9 (by hand, or by restoring
`.prikk/FORMAT` from an older copy). Run `prikk format upgrade`: it prints `repository format: upgraded from 9 to 10`. Where the chain disagrees with the
anchor, the refusal is `PRIKK-TRUST-CHAIN-BROKEN`'s instead.

### `info [PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED]: the trusted-history cache (.prikk/cache/trusted-history.v1) is damaged: it stops nothing and grants nothing, and verify does not read it`

Not a failure: the cache only saves a write from judging the same history again. `prikk doctor --rebuild-caches` removes it
(`--plan-only` first), and the next write judges the history once and keeps it again.
- **Where the note says the path holds a directory** (or a symbolic link): prikk did not write it and will not remove it, and `--rebuild-caches` refuses. Move it out of
  the way; until then, no write keeps what it judged.
- **Where it says the path could not be inspected:** make `.prikk/cache` and the file readable to prikk, then run `--rebuild-caches`
  again; it refuses until then and removes nothing.

### `trust-record-exists: … an import of another file was started here and not finished (.prikk/trust/import.journal names it …)`

A `trust import` was killed part-way, and the fresh repository you are importing into still holds its journal, which names the file by the
SHA-256 of its bytes. `prikk doctor` warns `PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`, with the hash. Nothing else was written to it. Either
complete the import with the file whose hash is named (`prikk trust import <file>`), or start again in a new, empty directory with `prikk init` and import there. Do not remove the journal by hand: the partly written record would then refuse every file.

## Sync and bundles

### ``error: precondition not met: bundle import: this delivery classifies as `rollback` against remotes/<name>'s current pointer -- refusing rather than silently rewriting received history; …``

The delivery is a `rollback` (older than what you hold), `diverged` (both sides moved) or `does-not-connect` (no shared history) against the received pointer it would replace. Nothing was written, and nothing is wrong with your repository. To take it anyway (an older backup, say), pass `--allow-non-fast-forward`; where the pointer holds work the branch lacks, merge it first. `archive import` refuses the same way ([What `bundle` refuses](../reference/commands/share.md#what-bundle-refuses)).

### ``not adopted: heads/main (RefState …) and this bundle (RefState …) both advanced from RefState …, so neither holds the other; the history is kept as remotes/heads/main …``

`prikk bundle import --adopt` did not move the branch (exit `0`): the bundle and your branch each added states after one shared state. The delivery is kept under `remotes/heads/main`, and nothing else was written. The sentence names the next step:

- **A maintainer key here:** `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main`.
- **No maintainer key here:** the other maintainer does the merge in a new repository and sends you a `--with-ref-log` bundle, which this repository adopts.

Both ways, with and without a key: [When an import does not move the branch](shared-branch.md#when-an-import-does-not-move-the-branch). What the other repository does with your merge: [the branch moves by one state of its own](shared-branch.md#when-the-delivery-holds-your-tip-the-branch-moves-by-one-state-of-its-own).

### ``not adopted: this delivery leaves out work of heads/main: block …, where heads/main is here, is not in its history …``

`prikk bundle import --adopt` did not move the branch (exit `0`): the delivery's tip does not hold a block that moving the branch would drop, either the branch's own (*work of heads/main*) or one the sender's branch had on the way (*leaves out block …, which heads/main held on the sender's side before*). It is kept under `remotes/heads/main`, and the branch, the worktree and the refs under `heads/` are what they were. The sentence names the first block it lacks. With a key here, `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` brings the work in; without one, or where the block is the sender's, the sentence says who acts. [Each case](shared-branch.md#when-an-import-does-not-move-the-branch).

### ``not adopted: … sealing it signs, which needs a maintainer key this repository does not have: whoever holds one runs `prikk seal …` here before adopting …``

The same import, in a repository with no maintainer key that can sign, found unsealed work for the branch, a dirty worktree or a closed branch. `seal`, `commit` and `branch reopen` sign and would refuse here, so the sentence says who runs them: whoever holds a maintainer key, in this repository. For a dirty worktree, restore those files (`prikk worktree-status` lists them). Nothing was written. [Each case, with and without a key](shared-branch.md#when-an-import-does-not-move-the-branch).

### ``error: bundle import --adopt: this bundle carries no ref-log records and this repository has no usable maintainer key of its own: …``

Adopting a bundle without ref-log records (a plain `bundle export`) signs one record for each new state, and this repository has no key that can sign. Nothing was written. Ask the sender for `prikk bundle export --ref heads/main --with-ref-log --output <file>`, which needs no key of yours, or make a key and adopt it: `prikk key generate --out <path> --role maintainer` prints its id and public key, then run the `prikk trust maintainer add` line it prints (`prikk setup` is refused in a repository that exists; `prikk key status --role maintainer` says where prikk looks for the seed, and what is missing). `bundle preview --adopt` refuses the same way.

### ``ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG] … a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again …``

An adopting import was stopped after the branch's pointer moved and before its log did. **With a maintainer key,** `prikk ref complete heads/main` finishes it. **Without one** (it signs): run the same import again, with the same bundle or archive, or any `--with-ref-log` bundle that carries the record. It finishes the publication from that record and signs nothing. A killed `archive import` leaves a journal, and then `verify` names the same import again, or `prikk doctor --cancel-import <id>`, and not `ref complete`: every writer refuses while the journal is present ([that entry](#error-lock-conflict-an-archive-import-did-not-finish-id-id-every-repository-writer-refuses-while-its-journal-is-present----)). A killed import leaves locks, which the rerun refuses until each is cleared ([Locks and crashes](#locks-and-crashes)). The whole order: [An import that was stopped](shared-branch.md#an-import-that-was-stopped).

### `error: precondition not met: this <bundle|archive> declares repository format <n>, and this repository is format <m>; …`

The bundle or archive comes from a repository of format 8 or later, which may hold non-ASCII paths, and this repository is format 6 or 7, which cannot. Nothing was written, and nothing is damaged. Run `prikk format upgrade`, then import again. There is no downgrade: a prikk older than this one cannot open the result.

### `error: … declares repository format <n>, which this build does not know how to read; … so this is not damage -- …`

The bundle or archive names a format this prikk does not know: a newer prikk wrote it, and its checksum is sound. Use a prikk that reads that format, or ask the sender for a file made in a format you have. Both refusals are in [What `bundle` refuses](../reference/commands/share.md#what-bundle-refuses).

### `error: integrity error: existing container record for <id> differs from candidate -- this repository is format 6, …`

You were sent an object you already hold, with signatures yours does not carry: a second signer of the same patch or block. A format-6 repository holds one record for each object and cannot keep both. Run `prikk format upgrade` (format 10 merges the signatures), then repeat the import or accept.

### `error: integrity error: patch-exchange accept: object <id> changed between validation and writing -- <done> of <total> objects were already written, …`

`sync accept` reads the artifact twice, to validate every object and to write it. The file changed between the reads (a copy still being written, a sync tool, an editor), so the changed object was refused before it was written. The objects written before it were validated first and can stay. Run the same `sync accept` again once the file is stable; stored objects are skipped. If another tool touches the drive, copy the artifact to a local path first.

### ``error: precondition not met: received tag tags/<name> (<id>)'s patch set is not held locally yet -- no branch here holds the history the tag names. Nothing is damaged: …``

`prikk sync adopt-tag` makes a local tag at a block of this repository that holds the tag's history, and no local branch holds it yet (`prikk sync tags` says `NotHeld`, in the same words). The tag was received, and nothing is damaged: the object index is sound, `prikk verify` passes and `prikk doctor --repair-index` finds nothing. 0.71.0 and 0.72.0 added *a container holds it and the object index does not list it* to this refusal, which sent people to a repair that does nothing.

Bring the branch that holds the tag's history here first, as a local branch: `prikk bundle import --input <file> --adopt` of a bundle of it, or `prikk sync seal` for work taken in with `prikk sync accept`. A branch that is only received (`remotes/heads/<name>`) does not count. Then run `prikk sync adopt-tag tags/<name>` again.

### ``error: precondition not met: export refuses: the object <id> (in the blob container) is <n> bytes, over the per-object bound of 268435456 bytes, and the archive would carry it; …``

`prikk archive export` would write an object that `archive import`, `archive verify` and `bundle import` refuse, because it is over 256 MiB of encoded size (a file's content plus 69 bytes). Nothing was written. The object is named by its id; a branch reaches it (a file of that size was committed and sealed), or the export could not tell what nothing reaches and would write everything, in which case the sentence says why (*Nothing could be left out of this archive, so every object here is judged*), and the object may be one that nothing reaches.

A copy of `.prikk/` is the backup of such a repository. `prikk bundle export --ref <branch>` of a branch that does not reach the object works, and adopted in a new repository it is a store without the object. If a file was committed over the bound and taken back with `prikk uncommit`, the archive leaves it out and nothing refuses. [Backup and Restore](backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit).

### `error: precondition not met: sync seal <ref>: claim <id> builds on block <id>, which <ref> does not reach …`

The claim was made on a block that the tip of `<ref>` does not reach: `<ref>` has no history yet, is behind, or is on another line. Sealing would drop that history, so nothing was written. The message names one next step ([What `sync` refuses](../reference/commands/share.md#what-sync-refuses)):

- **A local branch holds that history:** `prikk branch create <ref> --from <branch>`, then the same `sync seal`.
- **`<ref>` exists, and no branch holds that history** (two machines took each other's work with `sync seal`): a bundle and a merge in each direction. The message names the commands, with the bundle files beside the repository: a bundle left in the worktree is committed with the next commit. The walk: [More Than One Machine](more-than-one-machine.md#6-when-both-machines-worked-at-the-same-time).
- **The claims for that history are accepted here** (`prikk sync pending`): one `prikk sync seal <ref> --claim <id>` for each, in the order named, then the refused command.
- **Neither, and `<ref>` does not exist:** carry the branch it belongs to first (`sync have`, `sync build`, `sync accept`, `sync seal`), then create `<ref>` from it.

See [Sync](sync.md).

### ``error: integrity error: the log of work taken back (`.prikk/unaccepted.container`) …``

The file that remembers what `prikk sync unaccept` took back is not whole. Prikk never reads it as *nothing was taken back*: that would bring withdrawn work back into the pending list, into a seal and into the next archive. The sentence says the way out.

- **`… ends in an incomplete record (N byte(s): a sync unaccept or sync accept was stopped while it wrote) …`:** the commands that write the log refuse (`sync accept`, `sync unaccept` and `doctor --unaccept-all`), and, since 0.73.0, so do `sync seal` and `archive export`: a seal or an archive made over the end would carry what a stopped command may not have taken back. `sync pending` goes on and prints one `note:` line saying that the last of them may not have been done (JSON: `unaccepted_log_incomplete_end_bytes`). `verify` warns (*warning: unaccepted log has an incomplete tail at byte offset \<n\> (\<k\> byte(s)); run `prikk doctor --repair-tails`*) and exits `0`. Run `prikk doctor --repair-tails`: it removes the incomplete bytes, saving them first, and says that the last command may not have been done. `prikk sync pending` shows what is pending.
- **Damaged inside, or the file is missing** (at format 12 a missing log is damage): `sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept` and `archive export` refuse, and `verify` exits `1` and names the log. `commit`, `seal`, `log` and the bundle commands do not read the file. `prikk doctor --unaccept-all --plan-only` lists the claims and patches and writes nothing; `prikk doctor --unaccept-all` keeps the damaged file in the recovery log and writes a new log that takes back every accepted claim whose patches no block holds ([`--unaccept-all`](../reference/commands/repair.md#--unaccept-all)). **The cost:** accepted work that you still wanted is no longer pending either. `prikk sync accept <artifact>` of an artifact that carries it brings it back, so keep the artifacts.

**Do not move `.prikk/unaccepted.container` aside or delete it.** That brings back the work that was taken back. A log that holds a byte under a `.prikk/FORMAT` below 12 (a marker that is old, damaged or lost) is a contradiction, since 0.73.0: `prikk verify` exits `1` and says so, and `sync pending`, `sync seal` and `archive export` refuse, while `commit` and `seal` go on. The one way out is `prikk format upgrade --to 12` (`prikk format upgrade` where the marker is lost, or where it reads 6 over files no format below 9 writes). It writes the marker whatever the log holds, keeps the log as it is, and then names the log's own way out where it needs one: `prikk doctor --repair-tails` for an incomplete end, `prikk doctor --unaccept-all` for damage inside.

Prikk 0.72.0 read the log as *nothing was taken back* under such a marker and said to move it aside. On 0.72.0, write `.prikk/FORMAT` so that it holds `12` and a newline (`printf '12\n' > .prikk/FORMAT`) and run the same two commands.

## Locks and crashes

What a lock is, what each platform records about its holder, and what a power loss leaves are in [Locking](../reference/concurrency-locking.md). How an interrupted publication is finished is in [Ref Pointer and Ref Log Recovery](../reference/durability-recovery.md#ref-pointer-and-ref-log-recovery).

### After a command that writes a branch was stopped

A command that writes a branch (`branch create`, `tag create`, `merge`, `seal`, `sync seal`, `sync adopt-tag`, `bundle import --adopt`, `archive import --adopt`) can be killed between its two writes: the ref's pointer, then its log record. Clear the lock it left (the *lock conflict* entries below), then run `prikk verify` **before anything else**. What `verify` names decides:

| `verify` names | what to do |
|---|---|
| only `prikk doctor --repair-tails` (*warning: ref log has an incomplete tail at byte offset \<n\> (\<k\> byte(s)); run `prikk doctor --repair-tails`*) | run it |
| `prikk ref complete <ref>` or `prikk seal --allow-no-audit` (the warning about an incomplete tail, if there is one, says the publication issue comes first) | run that command (with no key of your own: the same import again, as the line says) |
| an `archive import` was stopped (its journal is present) | the same import again (it resumes), or `prikk doctor --cancel-import <id>`; where the journal does not read, only the cancel. `ref complete` is not named: every writer refuses while the journal is present |

**`verify` names one command, the one that works where the repository stands.** Beside a pointer that leads the log, the incomplete end behind it is that publication's own leftover: `ref complete`, `seal` and the stopped command again save it in the recovery log (`prikk doctor --recovery-list`), cut it and write the record whole, so `verify` does not name `--repair-tails` there (the warning says the publication issue above comes first). Where no pointer leads, the end is nobody's publication, and a command that publishes refuses over it, **before it writes**, naming `prikk doctor --repair-tails`: run it, then the command again. An import (`bundle import --adopt`, `archive import --adopt`) asks the same for each branch it will move before its first write.

**A repository that 0.72.0 or an earlier prikk left in a worse state.** Those versions could write a record behind an incomplete end that was not the publication's own (`ref complete`, `seal`, an adopting import, an `archive import` that landed a received ref), exit `0`, and leave a ref log in which `commit`, `seal` and `branch create` refuse for good (*error: integrity error: the ref log has a damaged record at byte offset \<n\> …*), and `--repair-tails` refuses that too. No history is lost. The way out is a new repository:

1. For each branch: `prikk bundle export --ref <branch> --output <file>`, **without** `--with-ref-log`.
2. In a new repository (`prikk setup <new-dir>`, with the key that sealed the history adopted, as in [Backup and Restore](backup-restore.md#restore)): `prikk bundle import --input <file> --adopt` of each.

**A repository with no key of its own** gets a new repository with no key either, and a bundle without ref-log records cannot be adopted there. Export the branches that did not stop with `--with-ref-log`. The export with records of the branch that stopped is refused: import the same delivery again, in the new repository.

### ``error: lock conflict: <kind> lock already exists: <path> -- its holder, pid <n>, appears to be running: wait for that process to finish, then run the command again``

Another prikk process is writing this repository and still runs. A writer waits up to 5 seconds, and the refusal then ends `(waited 5 s: pid <n> still appears to be running)`. Wait for that process to finish, then run the command again. `PRIKK_LOCK_WAIT_SECONDS` changes the wait ([Waiting for a lock](../reference/commands.md#waiting-for-a-lock)). `prikk unlock` lists the lock as `appears running -- do not clear` and clears it only with `--force`, which can corrupt what that process is writing.

### ``error: lock conflict: <kind> lock already exists: <path> -- run `prikk unlock` to list held locks, or `prikk unlock --lock <path>` to clear one once the process that held it is confirmed gone``

A prikk process that was writing died, or its holder cannot be judged, and its lock file is still there. `prikk unlock` lists every held lock with the recorded pid, start time and liveness; `prikk doctor` reports each as `info [PRIKK-DOCTOR-HELD-LOCK]`. A killed command can leave more than one lock (a commit leaves two; a killed `bundle import --adopt` or `archive import --adopt` several). Once you have confirmed that the process is gone:

- **`does not appear to be running`:** `prikk unlock --lock <path> --yes` clears it. That is still not proof, so confirm it yourself. Where one process left several (*N of these were left by one process (recorded pid P)*), `prikk unlock --pid P` clears all of them after asking once, and none if any of them does not read *does not appear to be running*.
- **`unknown`** (another PID namespace or machine, an older prikk, or a lock cut short by a writer killed while it created it): `--yes` refuses and names `--force`. `prikk unlock --lock <path> --force` clears it, and can corrupt what a live process is writing.

Then run what the stopped command left due: for a command that writes a branch, [the entry above](#after-a-command-that-writes-a-branch-was-stopped); for a stopped checkout, what `prikk status` or `prikk doctor` names; otherwise the same command again. The words: [What the three liveness words mean](../reference/concurrency-locking.md#what-the-three-liveness-words-mean).

### `error: precondition not met: another command is publishing <ref> (pid <n>, from its lock); run this command again when it finishes`

Another command is between the two writes of a publication, and its process runs. Nothing was written. A writer waits for it as for a lock, and then ends `(waited 5 s: the other command is still publishing)`. Run the command again when the other one finishes ([A Publication in Flight](../reference/concurrency-locking.md#a-publication-in-flight)). Where the publisher is gone, the message is the interrupted-publication one below.

### `error: precondition not met: the pointer and the log of <ref> disagreed when this command checked and agree now; run this command again`

Another command's publication of `<ref>` was between its two writes when this one looked, and had finished when the refusal was worded. Nothing is wrong and nothing was written. Run the command again. If it refuses with the same words every time and no other prikk command runs, run `prikk verify`.

### `error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published`

Something other than this command renamed, replaced or removed a directory under `.prikk` that the command had open: a backup or sync tool, a script, a person. The command noticed before it published, and wrote no ref, pointer or queue entry. Run the command again, then `prikk verify`. If the moved directory was a container directory (`containers/patch`, …), the move damaged the repository and `verify` fails: put the directory back, or restore it from a backup ([Directories Held While a Lock Is Held](../reference/concurrency-locking.md#directories-held-while-a-lock-is-held)).

### `error: repository has interrupted or divergent ref publication state`

`verify` found a ref whose pointer and log disagree: a command stopped between writing the pointer and its log record. **Read [After a command that writes a branch was stopped](#after-a-command-that-writes-a-branch-was-stopped) first.** The line under the error names the code and the way out:

- ``ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG]: authoritative pointer leads committed ref log by one transition; run `prikk ref complete <ref>` …``: any adopted maintainer key may finish it. The stopped command again does not: `branch create` refuses with *error: branch \<ref\> has an interrupted publication; run `prikk ref complete <ref>` …*.
- **Where a `seal` stopped there** and its queue still holds exactly the block's patches, the line names `prikk seal --allow-no-audit` first: it finishes the publication and the queue. `prikk ref complete` would finish the publication alone and leave the `seal` due.
- `PRIKK-VERIFY-REF-DIVERGENCE` (*ref-log chain or sequence diverges for \<ref\>*): the pointer cannot be finished (an untrusted signer, a broken chain, a missing target, or damage in the ref log). No command repairs it in place: keep the repository as it is and restore a sound copy.

### `error: precondition not met: repository mutation is blocked by an interrupted publication for <ref>: its pointer leads the ref log by one sound transition; …`

The same interrupted publication, met by a command that would write (`commit`, `seal`, `branch create`, `merge --into`, `trust maintainer add` and the rest). Nothing was written. The message ends with the command that clears it, as the `verify` line does: `prikk ref complete <ref>` (it signs: it needs a maintainer key adopted here), or `prikk seal --allow-no-audit` where the queued patches are already sealed in the block the pointer names. A repository with no key is told to run the cut import again ([An import that was stopped](shared-branch.md#an-import-that-was-stopped)).

### `error: precondition not met: repository mutation is blocked by incomplete ref publication: <state>; …`

A command that would write found the ref stores in a state it will not write over. Nothing was written. Each state names its own way out ([After a command that writes a branch was stopped](#after-a-command-that-writes-a-branch-was-stopped) has what `verify` names after a stopped command):

| The sentence says | The way out |
|---|---|
| `a seal stopped after it published, before it cleaned the queue (…)` | `prikk seal --allow-no-audit` ([below](#prikk-verify-ref-active-cleanup-pending)) |
| `the ref pointer index has a damaged record` | `prikk doctor --rebuild-pointer-index --plan-only`, then without `--plan-only` |
| `the ref log is ahead of the pointer index for <ref>` | the same rebuild. It refuses a pointer the log does not hold, or one more than one transition ahead, and says so |
| `a ref-log record carries a time this version never writes (…)` | legacy data; `prikk verify` reports `PRIKK-VERIFY-REF-LEGACY-TIMESTAMP` and names the way out |
| ``run `prikk verify`, which names the way out of this state`` | a state the sentence cannot name; `prikk verify` and `prikk doctor` print the way out |
| `<ref> names RefState <id>, which this repository does not hold; …` | restore a sound copy (the next entry) |
| `<ref> names RefState <id>, which the object index does not list although a container holds it: …` | `prikk doctor --repair-index` (the entry after that) |

### `error: integrity error: <ref> names RefState <id>, which this repository does not hold; no command repairs a missing RefState in place: restore a sound copy …`

The object a ref points at is in no container. Every command that reads the ref prints this. `prikk doctor --repair-index` and `--rebuild-pointer-index` do not restore it. Restore a sound copy: `prikk setup <new-dir>`, then, there, `prikk archive verify <backup>` and `prikk archive import <backup> --adopt` ([Backup and Restore](backup-restore.md#restore)).

### ``error: integrity error: <ref> names RefState <id>, which the object index does not list although a container holds it: run `prikk doctor --repair-index` …``

**Nothing is lost.** The object is in a container, and the object index (`containers/index.container`), which only lists where the records are, does not name it: the file is gone, or it was cut at an entry. Every command that reads the ref prints this, and so do `verify` and `doctor` (`ref-state-index-lost`). Run `prikk doctor --repair-index`: it rebuilds the index from the containers and touches no container. Then `commit`, `seal` and `verify` work as before, and commits waiting for a `seal` are still queued. The same advice ends the sentence wherever a block, a blob or a lifecycle replay says an object is missing and a container holds it.

### `error: integrity error: the ref log has a damaged record at byte offset <n>: <detail>; this is not an incomplete publication and no seal retry resolves it, and no repair removes a damaged record from the middle of the log. …`

A complete record in the ref log fails its checksum: damage, not an interrupted write. Every command that publishes refuses, and so do `ref complete` and the pointer-index rebuild, and `--repair-tails` refuses interior damage. 0.72.0 and earlier could leave exactly this, by a command that wrote behind an incomplete end that was not its own; since 0.73.0 such a command refuses first ([After a command that writes a branch was stopped](#after-a-command-that-writes-a-branch-was-stopped)).

Keep the repository as it is, and take its branches to a new repository the same way: `prikk bundle export --ref <branch> --output <file>` for each, then `prikk bundle import --input <file> --adopt` there. Where a command reported success and left this damage, `--with-ref-log` bundles work too (a repository with no key of its own needs them). An archive is no way out: `archive verify` fails it and `archive import` refuses it.

### `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`

`verify` and `doctor` print ``ref-publication [PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING]: pointer and log agree but matching active publication state remains``, with the way out ``run `prikk seal --allow-no-audit` for the affected ref, with the maintainer key that seals here``. A `seal` was stopped after it published its block and before it emptied the queue, which still holds exactly the patches that block sealed. Nothing is lost and nothing is damaged. `prikk status` shows them as queued (`queue.already_sealed` in `--format json` names the block), and `commit` and `uncommit` refuse, naming the block. Run `prikk seal --allow-no-audit`: it finishes the cleanup and publishes nothing new.

### ``note: active WAL ref metadata exists but the active WAL is empty; the next `prikk commit` replaces it``

`verify` prints this note, and `doctor` reports `info [PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS]` (`…-MALFORMED-DEBRIS` where the file is damaged): `.prikk/active/default/ref-name` names a branch while the queue is empty. Do nothing: the next `commit` replaces the file.

### `ref-publication [PRIKK-VERIFY-REF-CANDIDATE-DEBRIS]: non-authoritative ref pointer candidate remains`

A file in `.prikk/refs/tmp`, which no command writes or reads. It refuses no writer, and `verify` exits `0`. Run `prikk doctor --remove-ref-candidates --plan-only`, then the same command without `--plan-only` ([`--remove-ref-candidates`](../reference/commands/repair.md#--remove-ref-candidates)). A directory or a symbolic link there makes `verify` fail its `refs` stage (*unexpected non-file in ref candidate directory*). An empty directory is removed the same way; for anything else, look at what it holds, then remove it yourself.

### `error: lock conflict: an archive import did not finish (id <id>); every repository writer refuses while its journal is present -- …`

An `archive import` was stopped (killed, or the machine was lost) after it wrote its journal, `.prikk/import/journal`, and before its commit point. Every writer and every import refuses while the journal is present. `verify` is not affected, and `doctor` names it as `PRIKK-DOCTOR-INTERRUPTED-IMPORT`. Where the import also left lock files, run `prikk unlock` for them first, once no holder runs. Then:

- **`prikk doctor --cancel-import <id>`, then the same import again.** `--plan-only` says what it would do first. It saves the bytes it cuts to the recovery log, cuts the import back, removes the files the import wrote that are unchanged since, keeps and names the ones you changed, and empties the journal. It removes files, not the directories the import may have created: where it leaves any, its last line names them (*left 2 empty directories the import may have created (it removes files, not directories): a, a/b*), and you can `rmdir` them.
- **The same import again, without cancelling,** resumes it. Where the stop left an incomplete end in the ref log, the resumed import saves it in the recovery log, cuts it and goes on ([that entry](#after-a-command-that-writes-a-branch-was-stopped)). `verify` and `doctor` name both ways.

Where a file the import wrote has been changed, the resumed import (and `branch switch`) refuses with *the worktree is not clean against \<ref\>: \<path\> (modified); an archive import did not finish (id \<id\>); nothing was written …*, and names each way out: put the file back as the import wrote it; or `doctor --cancel-import <id>`; or move the changed files aside and run the import twice (the first cuts the import back and exits `1`). [Backup and Restore](backup-restore.md) walks each.

### `error: lock conflict: the archive import journal (.prikk/import/journal, id <id>) does not read: it is <why> …`

The journal is not empty and is too short, has a checksum that does not match, or is not a journal: a full disk or a damaged file cut it. Every writer and every import refuses, and the sentence names `prikk doctor --cancel-import <id>` (the id is the first 16 hex characters of the SHA-256 of the journal's bytes). Run it (`--plan-only` says what it would do first): it saves the journal's bytes to the recovery log, empties the journal and **removes nothing else**, because nothing can say what the import wrote. Then run `prikk verify` and read [After a command that writes a branch was stopped](#after-a-command-that-writes-a-branch-was-stopped) before you run what it names, and run the same import again. A journal of a newer version is not this: finish or cancel it with that prikk, or upgrade.

## Something not listed here

Run [`prikk doctor`](tutorial.md#doctor). It diagnoses, and its recommendation lines usually name the next step. If they do not, the message is real, and this page does not list it.

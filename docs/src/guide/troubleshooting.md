# Troubleshooting

Each section below is a message `prikk` prints, under the area it comes from: what it means, then the way out. Search this page for
the words you saw; a placeholder such as `<path>` stands for the part that varies. What each command does is in the
[command surface reference](../reference/commands.md); what every `verify` and `doctor` finding means is in [integrity and recovery
diagnostics](../reference/integrity-recovery.md).

- [Setup and keys](#setup-and-keys)
- [The worktree](#the-worktree)
- [Branches and refs](#branches-and-refs)
- [History and integrity](#history-and-integrity)
- [Trust](#trust)
- [Sync and bundles](#sync-and-bundles)
- [Locks and crashes](#locks-and-crashes)
- [Something not listed here](#something-not-listed-here)

## Setup and keys

`prikk key status` reports each key's state below without a commit or a seal to provoke it, and exits `0`: the file in effect, whether
it is usable, and why not. See [Can I Sign Here?](security-setup.md#can-i-sign-here), and [First Run](first-run.md) for where the
key directory is.

### `error: author signing is required: no seed at <path>. Create one with …`

There is no AUTHOR seed where prikk looked, and every commit is signed. The message names the file and three ways out: create it
with `prikk key generate --out <path>` (on Windows, where `--out` refuses: `prikk key generate`, then save the seed it prints as the file the message names, and its key id beside it as `<file>.key-id`), run `prikk setup` in a new project directory, or set `PRIKK_AUTHOR_SEED_FILE` to a seed file
you already have.

If you did create a seed and this still appears, `prikk key status --role author` shows the path it resolves. `reason: override-missing`
means `PRIKK_AUTHOR_SEED_FILE` is set and names no file.

### `error: maintainer signing is required: no seed at <path>. Create one with …`

The same as [the AUTHOR case](#error-author-signing-is-required-no-seed-at-path-create-one-with-), for the MAINTAINER seed `seal`
signs with: a second key, distinct from the one `commit` uses (see [the tutorial](tutorial.md#sealing--and-the-second-key)).

### ``error: <path> is readable by group or other (mode <mode>); run `chmod 600 <path>` ``

A seed file that anyone but you can read is not used. Run the `chmod` the message names. `prikk key status` reports the file as
`reason: readable-by-others (mode <mode>)` until it is fixed. Unix only: on Windows the key directory is `%APPDATA%\prikk`, which is
per-user by the platform's own permissions.

### `error: <path> holds <n> bytes, not a whole seed (64 hex characters and a newline), as an interrupted setup or key generate leaves it; …`

The seed file holds fewer than 64 hex characters. prikk cannot tell a file a killed `setup` or `key generate` left from a seed
that once signed and was damaged later, so the message gives both ways out:
- **if this key never signed anything** (a new install), remove the seed and its `.key-id` file (both are named; prikk never deletes a
  key file), then run the command again;
- **if it did sign**, the seed is damaged: **restore it from your backup**. The message names the key id, which says which backup. Do
  not remove the files in this case: they hold that key's name.

The key-id file has two messages of the same shape, with the same two ways out:
- ``author signing refused: <key-id file> holds <n> bytes, not a whole key id, as an interrupted setup or key generate leaves it; …``;
- ``author signing is required: <key-id file> is here and <seed> is not: no key exists here, …``.

A file `<name>.tmp.<pid>.<n>` beside a key file is a copy a killed run left. prikk never uses it, and you can remove it.

### `error: <path> must be 64 hex characters, got <n>; this is not a seed …`

The file is longer than a seed, or shorter and holds a character that is not hex (a shorter file of hex digits only reads as the
interrupted one above). A file of the right length with a character that is not hex reads `<path> contains a non-hex character;
this is not a seed …`. Neither is what a killed run leaves, so the way out is the backup: if the file was damaged,
restore it from your backup (the key id is in the `.key-id` file beside it). `prikk key status` reports both as `reason: undecodable`.

### `error: author signing refused: <key-id file> holds key id <id>, but the seed at <path> derives <other> -- the file does not belong to this seed. …`

The key-id file beside the seed names another key: the seed was replaced, or the file was copied or edited. Restore the seed the file
belongs to, or restore the file from your backup. The message says what removing the file would do: a seed with no key-id file signs under the legacy
id `author` or `maintainer`, not under the id the file held ([a seed with no key-id file](first-run.md#a-seed-with-no-key-id-file)). To sign under an id of your choosing, set `PRIKK_AUTHOR_KEY_ID`
or `PRIKK_MAINTAINER_KEY_ID`; never edit the file. For the MAINTAINER key the message begins `maintainer signing refused:`.
`prikk key status` reports `reason: key-id-file-mismatch`, with both ids.

### `error: cannot write the seed to <path>: the directory <dir> does not exist; create it first (…), …`

`prikk setup --author-seed-out/--maintainer-seed-out <path>` and `prikk key generate --out <path>` write into a directory you name, and
prikk does not create it. Run the `mkdir -p <dir>` the message names, then the command again. Nothing was written: no repository, no
seed. A file where the directory should be reads `<dir> is not a directory`; a directory you cannot write into reads ``the directory <dir>
is not writable: … ; fix its permissions (`chmod u+wx <dir>`) or name another directory``.

### ``error: precondition not met: no maintainer key is adopted in this repository yet; run `prikk trust maintainer add` (…)``

Your MAINTAINER key exists, and this repository does not trust it yet. Adopt it once per repository: run `prikk trust maintainer add
--key-id <id> --public-key <hex>` (`prikk key status --role maintainer` gives the id, `prikk key public --role maintainer` the public key),
then seal again.

The message's parenthesis names the other way here: a trust policy container that replays empty reads the same. If you know a key was
adopted in this repository before, run `prikk doctor`.

### `error: precondition not met: no adopted maintainer key can be read: the trust policy container holds <n> byte(s) that are not a whole snapshot (…); …`

The trust policy file was cut short, or its first adoption was interrupted. It reads the same in every format. **The way out is three
steps, in this order:**
1. `prikk doctor --repair-tails`, which removes the partial bytes (`trust policy: truncated <n> trailing byte(s)`);
2. `prikk trust maintainer add` with the key's id and its **original** public key;
3. the command again.

The message names the first two. In a repository of format 8 or below, `trust maintainer add` refuses while the partial bytes are there
(`the trust policy container has an incomplete tail at byte offset 0 …`, naming `--repair-tails`), so the repair comes first. From
format 9 `trust maintainer add` writes the trust chain and does not meet those bytes; `doctor --repair-tails` still removes them.

### ``error: precondition not met: <path> already holds a repository; to use your existing maintainer key here run `prikk trust maintainer add --key-id <id> --public-key <hex>`, or pick a different directory for a new project``

`prikk setup` makes a repository and keys, and this directory already holds a repository with history, a queue or an adopted key. Nothing
was done. To work in this repository with the keys you have, run the `prikk trust maintainer add` the message spells out from your key
directory (the sentence names a different command where the repository's record says your key is already adopted, adopted under another id, retired, or removed under another id, or
where the id is bound to another key: see *Pointed at a directory that already holds a repository* in the first-run guide). To start a new project, point `setup` at another directory. A directory that holds only what `init` makes is not refused:
`setup` finishes it.

### error: precondition not met: no prikk repository at \<path\>

There is no `.prikk` in the directory you ran the command in, or in the path you passed. Run the command in a repository, pass its root
as the path, or make one with `prikk setup <path>`.

### error: precondition not met: .prikk is a symbolic link (to \<target\>); …

prikk does not follow a symbolic link to its repository directory: the directory a repository lives in is the one that holds it. Run
prikk where the repository is (the message names the link's target), or move that directory here in place of the link. Nothing was
written.

### error: precondition not met: .prikk is not a directory (it is a regular file); …

The `.prikk` here is a file (the message names its kind: a regular file, a FIFO, a socket, …). prikk never reads, writes or deletes it.
Move it out of the way, then run the command again, or `prikk setup` to make a repository here. With `--format json` the refusal is
`refused`.

### ``error: precondition not met: the format marker .prikk/FORMAT is absent: an `init` did not finish here: `prikk init` finishes it``

`.prikk` holds only what a killed `prikk init` leaves, and no marker (or an empty one). Run `prikk init`: it finishes the repository and
writes the marker. Run here, `prikk init` itself begins its message with ``if another `prikk init` is creating this repository now, run
`prikk init` again when it has finished; …``: it meets this state only where another `init` is still writing.

<a id="format-marker-lost"></a>

### ``error: integrity error: the format marker is lost (.prikk/FORMAT is absent): `prikk format upgrade` verifies the repository and writes format 9, format 10 where the chain's anchor (…) is there, format 11 where the chain holds a record that moves a retired key's point earlier, or format 12 where it holds a retirement of an AUTHOR key; or restore a sound copy …``

The repository holds more than `init` makes, so the format number it had cannot be read back, and `init` refuses to guess it. Run
**`prikk format upgrade`**. It runs `prikk verify`'s check and, only if that passes, writes the marker: format 10 where the trust chain's
anchor (`.prikk/anchor/trust.container`) is there, format 9 where it is not, format 11 where the chain holds the record that moves a retired key's point earlier (0.69.0), and format 12 where it holds a retirement of an AUTHOR key (0.72.0), and says which. It changes no history and no keys.
- **At format 9, read its `limit:` line.** A format-10 repository that lost its anchor as well as its marker also reads as format 9, and
  the anchor no longer protects it. A second `prikk format upgrade` moves it to format 10 and makes a new anchor from the chain as it is
  then, so check the adopted keys first (`prikk trust maintainer list`).
- **If it refuses**, nothing is written, and `prikk verify` cannot say why (it needs the marker too): restore a sound copy, as the message
  says ([integrity and recovery](../reference/integrity-recovery.md)). If a killed `format upgrade` left its lock, `prikk unlock` lists it.

### `error: integrity error: the repository format marker .prikk/FORMAT holds "<bytes>", which is not a well-formed format marker (one of 6, 7, 8, 9, 10, 11 or 12 followed by a newline): …`

`.prikk/FORMAT` is there and damaged: a number without its newline (`10`), more than one newline, a carriage return, or text that is not a
number. The message quotes what it holds, escaped (at most 64 bytes). A damaged marker is a lost one whose number is not known, and the
way out is the same: **`prikk format upgrade`**, as [above](#format-marker-lost),
or a sound copy. With `--format json` the refusal is `damaged-repository`.

### `error: integrity error: the repository format marker .prikk/FORMAT holds "<n>\n", and <files> hold what no format below 9 writes, so the marker is damaged: …`

The marker says 6, 7 or 8, and the repository holds a trust chain, its witness or its anchor, which no format below 9 writes. The
marker is the damaged part: it was edited, or restored from an older copy. Do not edit it again. **Run `prikk format upgrade`**, as
[above](#format-marker-lost);
if it refuses, restore a sound copy. With `--format json` the refusal is `damaged-repository`.

### `error: unsupported format version: <n>`

The marker names a format this prikk does not read, such as `13`: the repository may have been made by a newer prikk. prikk never
touches it, `format upgrade` included. Use the prikk that made it ([release compatibility](../reference/release-compatibility.md)).

### `error: integrity error: <path>: read target is not a regular file`

What is at `<path>` is not a file: a directory, a socket, a device or a link stands where prikk keeps one (`.prikk/cache/commit-index.v2` is the one met in practice; *stat target* and *mutation target* say the same of a file's state and of a write). prikk reads or writes nothing through it, and nothing was changed.

A file under `.prikk/cache` holds only what `prikk doctor --rebuild-caches` rebuilds, so the way out is to remove what is there (an empty directory: `rmdir <path>`; anything else, after you have looked at it) and run `prikk doctor --rebuild-caches`. For `commit-index.v2`, **`doctor --rebuild-caches` refuses with the same sentence until it is removed.** A directory at `trusted-history.v1` is refused with its own sentence (*… is a directory, not the file prikk keeps there, and prikk does not remove what it did not write: move it out of the way …*; see the `PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED` entry below). For any other path under `.prikk`, do not remove it: restore from a copy ([Backup and Restore](backup-restore.md#restore)).

### `error: i/o error: <path>: Permission denied (os error 13)`

A write to a file under `.prikk` was refused by the operating system, and the message names the file. For a path under `.prikk/cache` (`commit`, `doctor --rebuild-caches`),
the directory is not writable by the user running prikk: make it writable (`chmod u+w .prikk/cache`, or give it back to the user that owns the repository) and run the command
again. Nothing was written by the refused write.

The same message, naming a **working file or folder** (`commit`, `diff`, `worktree-status`, `doctor --rebuild-caches`), means this user may not read or enter it: give the permission back (`chmod u+r <file>`, or `chmod u+rx <folder>`) and run the command again. Do not move the file away and `commit`: a commit then records that the file is **deleted**, and its content is out of the next state. `verify` and `doctor` do not fail for it: a path of the working tree that does not hold a readable file is, for the commit-index, an entry that no longer matches (a cache; nothing recorded is wrong).

### `error: i/o error: repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities`

You ran a command that writes (`init`, `commit`, `seal`, …) on a platform other than Linux, macOS or Windows. Commands that only read
(`verify`, `log`, `status`, `doctor`) work wherever prikk builds; writing does not ([Platform Support](../reference/platform-support.md)).

## The worktree

`prikk worktree-status` lists what `commit` would record and what it would refuse, without committing ([Worktree Status](../reference/commands/record.md#worktree-status)).
Two states print no message of their own: files that came back or were lost after a power loss on Windows
([platform support, residual (a)](../reference/platform-support.md#the-durabilitycontract-methods-on-windows)), and a repository on FAT or exFAT, where no
executable bit is kept ([platform support](../reference/platform-support.md#what-is-not-covered-here)).

### `error: precondition not met: worktree has no node-addressed changes to commit`

Nothing changed since the last commit or seal: no new, edited or deleted file. Change something first. If you did edit a file and
`verify` or `doctor` reports [`PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`](#prikk-doctor-commit-index-divergence), the edit is hidden by the
commit-index; follow that section.

**From 0.70.0 the sentence names what it skipped:** *…; skipped, because commit never reads a nested repository's own `.prikk`: sub/.prikk*. A `.prikk` below the worktree root is another repository's own directory, and neither `commit` nor `prikk worktree-status` reads it (`worktree-status` prints it as *skipped* and gives it in `skipped` in its JSON). A file **beside** it (`sub/a.txt`) is an ordinary file and is committed. The nested repository's own directory is never recorded.

### `error: precondition not met: <path>: worktree symlink authoring is out of scope`

`commit` found a symbolic link where it records a regular file: an untracked link, or a tracked file replaced by one, a dangling link
included. prikk does not record symbolic links. Replace the link with a regular file, move it out of the repository, or add it to
`.prikkignore` ([Ignoring Worktree Paths](ignore.md)), then commit again. `prikk worktree-status` counts the same paths in
`refused paths:` and marks each `[refused: …]`.

### `error: precondition not met: <path>: existing TextFile cannot accept non-UTF-8 content`

A file recorded as text now holds bytes that are not UTF-8. prikk does not change a file's kind from text to binary or back. Restore UTF-8
content at that path, or delete the path, commit, and add the file again as a new one.

### `error: precondition not met: <path>: this name is not in Unicode normalization form C (NFC), …; its NFC spelling is <nfc>. …`

The file's name spells an accented letter as a base letter and a combining mark (`e` then U+0301) instead of the single character (`é`,
U+00E9). The two look the same, so the message writes non-ASCII characters as `\u{..}` and gives the NFC spelling. Another tool made the
name (macOS and some archive tools write names this way), and prikk never renames a file for you. Rename the file to the spelling the
message gives, then commit again. If a file with that spelling is already there, keep one of the two and rename or remove the other.

### `error: invalid name: this version … does not accept <U+XXXX> (<kind>) in a repository path: <path>`

The name holds a character no repository path may hold: a control character, a noncharacter, a line or paragraph separator, a
bidirectional control, or an invisible format character such as the zero width joiner (U+200D). Two names that differ only by such a
character look the same. Rename the file without it; no `format upgrade` changes this. The same character in history written by another
version is reported as outside what this version accepts, not as damage.

### `error: invalid name: backslashes are not allowed in repository paths`

A file's name cannot be a repository path: here it holds a backslash. A name that is not UTF-8 reads `invalid name: worktree path is not
valid UTF-8: <name>`. `commit` refuses the whole commit rather than skip the file; `prikk worktree-status` counts it in `unsupported
paths:`. Rename the file, or exclude it in `.prikkignore` ([Ignoring Worktree Paths](ignore.md)).

### `error: invalid name: case-insensitive path collision involving: <path> and <path>; the two are one name once Unicode case folding and normalization are applied, …`

`seal` (and `checkout`, `branch switch`, `extract`) found two paths that a case-insensitive or normalizing file system (macOS, Windows)
would make one file. The check is strict on every platform: `Strasse` and `straße`, `É` and `é`, and an NFC and an NFD spelling of one
name all collide. Nothing was sealed or written. `commit` records both; the refusal comes at `seal`. Rename or remove one of the two, commit
and seal. For a checkout, the history itself holds both: see the next section.

### `warning: the sealed tip block <id> … holds two paths that are one name under this version's Unicode case folding …`

`verify` and `doctor` found a branch tip, sealed by another version, that holds two such paths. The history is valid, and `verify` does not
fail on it. But `extract`, `checkout` and `branch switch` refuse to write both, so that tip cannot be written out as it is. Rename one, as the
message says (`prikk mv <one> <new name>`, then `commit` and `seal`); the new tip no longer collides and the warning goes away.

### `PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED`

`warning [PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED]: .prikk/worktree.baseline is absent or unreadable, so the check that refuses a commit onto a
worktree that is behind <ref> is off until the next commit, seal or branch switch rewrites it`

`.prikk/worktree.baseline` records which state the worktree was last written from; it is what lets `commit` refuse a worktree that is
[behind its branch](#error-precondition-not-met-refusing-to-commit-ref-is-now-at-block-block-and-this-worktree-was-last-written-from-block-block--run-prikk-branch-switch-ref-).
Run `prikk branch switch <the current branch>`. Where the worktree matches the branch it writes the record, says `recorded the worktree's
baseline for <ref>`, and changes no file. `doctor` warns only where that command would write it. If you have uncommitted changes, commit or
restore them first (`prikk worktree-status` lists them).

### `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`

The worktree holds the current branch's files, and its record still names the branch it was switched from. An older prikk's switch that stopped part-way leaves
this ([what older releases left](../reference/release-compatibility.md#what-older-releases-left)).
Run `prikk branch switch heads/<name>`, the command `doctor` and the refusals name. Do not commit onto the branch you left: the commit
would record `heads/<name>`'s files as your changes. If such a commit is already queued, do not seal it: `prikk uncommit <patch-id>` takes
it out and changes no file (it takes the newest queued commit, so take later ones back first). Then run the switch.

### `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`

The commit-index (`.prikk/cache/commit-index.v2`) lets `commit` skip reading a file whose size, times and identity match what it
recorded. It is a cache and holds no history: nothing recorded in the repository is wrong. A path that no longer holds a regular file (a folder, a link, a pipe, a file gone, a parent that became a file) is not a disagreement: there is no stat to match, `commit` reads what stands there, and `verify` and `doctor` say nothing of it. `verify` and `doctor` report a disagreeing
entry by what `commit` would do with it:
- **`commit` would not read the file, and leaves the edit out.** `verify` prints `error: commit-index cache disagrees with the worktree for
  at least one path` and `doctor` prints `error [PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE]: … the edit is left out of the commit`. The file's
  bytes changed and nothing `commit` checks did: a file system that keeps no change time, or a program that sets it. `commit` meanwhile says
  [`worktree has no node-addressed changes to commit`](#error-precondition-not-met-worktree-has-no-node-addressed-changes-to-commit).
- **`commit` reads the file again**, for any other disagreement, such as a damaged hash. Nothing is left out: both commands print a
  `warning`, and the next commit corrects the entry.

Run `prikk doctor --rebuild-caches` (`--plan-only` first to see what it reads). It reads every file `commit` would scan and writes the
index again, under the lock `commit` takes. The next `commit` then records the edit.

### ``error: precondition not met: checkout target for <ref> is not a checkpoint, so it carries no snapshot (…); use `prikk checkout --patch-plan --ref <ref>`, which replays without one``

`--snapshot-plan` and `--snapshot-materialize` need a snapshot, and `seal` writes one only at a ref's first block and every 64 blocks after
it. Most blocks have none; nothing is missing. Use the replay route the message names (`--patch-plan`, then `--patch-materialize`).

### ``error: precondition not met: the worktree was materialized from the snapshot of Block <block> on <ref> and is not replay-verified; run `prikk verify` to replay the repository and clear this``

`checkout --snapshot-materialize` wrote the block's signed snapshot, and the block has not been replayed in this repository. Until it has,
`commit`, `mv`, `seal`, `merge`, `sync accept`, `sync seal`, `rollback-draft --append-inverse` and `branch switch` refuse, so nothing derived
from an unverified worktree becomes history. Run `prikk verify`. When it finds nothing wrong it prints `provisional worktree: replay-verified;
marker cleared`, and the commands work again. If it prints `provisional worktree: kept`, fix what it reported first.
See [snapshot materialization](../reference/commands/read.md#snapshot-materialization).

### ``error: precondition not met: <old> -> <new>: the source is present in the worktree again, so the declared move is not what the worktree holds. Run `prikk mv <new> <old>` to drop the declaration, or `prikk mv <old> <new>` to make the move again``

A `prikk mv` declared that `<old>` became `<new>`, and the worktree says otherwise: most often the move was undone with a shell `mv`. Nothing is
missing or modified, so `worktree-status` counts it in `refused declarations:`. Run one of the two commands the message names:
`prikk mv <new> <old>` drops the declaration (it nets to no move), and `prikk mv <old> <new>` makes the move again. A shell `mv` back is not
a way out: it makes the state again. If both paths exist, `prikk mv` refuses either way until one copy is set aside.
See [Declared Moves](recording.md#declared-move-and-rename-authoring).

### `error: precondition not met: the worktree is not clean against <ref>: <path> (modified); commit it, or restore those files, before switching (…)`

`branch switch` replaces the tracked files with the other branch's, so it refuses while any of them differs from the branch you are on.
Each path is listed with what differs: `modified`, `missing`, `unsupported-path`, or `mode` (only the executable bit; `modified, mode` is
both). Commit the changes, or restore the files (a `chmod` back for `mode`), and switch again. Untracked files do not count and are never
touched. `merge --into`, `branch create --from`, `sync seal` and `archive import --adopt` onto the current branch refuse in the same words (`bundle import --adopt` says them after `not adopted:`, exits `0` and keeps the history as a received branch),
ending `before merging <from> into <into>`, `before creating <ref>`, `before sealing onto <ref>` or `before adopting <ref>`.

Where the message says ``its record says nothing was written here, so `commit` cannot record these yet``, the worktree's record is one an
older `init` wrote over history ([what older releases left](../reference/release-compatibility.md#what-older-releases-left)), and `commit`
refuses over it too. To keep your changes: take back a declared rename (`prikk mv <new> <old>`), move the changed files aside, run
`prikk branch switch <the current branch>` (it writes the record and brings back a deleted file), redo your changes and commit. To give them
up: restore the listed files (`prikk cat --path <path> --ref <the current branch> --output <path> --force`) and switch.

Where the message goes on ``a run stopped part-way: for each of these files that you changed, keep a copy of your changes elsewhere and put the
file back as <ref> holds it (`prikk cat --path <path> --ref <ref> --output <path> --force` …)``, a checkout or switch stopped part-way (see *worktree
materialization was interrupted* below). Do that for each file, then run the command the message ends with. A tracked file moved aside reads as
`missing`, and the next run refuses it unless `<ref>` has no such file.

### `error: precondition not met: the worktree is not clean against <ref>, which is closed: <path> (modified); keep a copy of your changes, restore those files, switch, then put your changes back: …`

A switch away from a closed current branch removes that branch's files, so the worktree must match it first. Keep a copy of your changes,
restore the listed files with the `prikk cat … --force` the message names (`prikk mv <new> <old>` takes back a declared rename), switch,
then put your changes back.

### `error: precondition not met: refusing to switch to <ref>: <n> in the way of its files: <path> (<why>); move them aside and run the switch again (nothing was written)`

A file of the other branch would land on a path that holds something that is not part of the branch you are on: usually an untracked file
of the same name (`a file that is not part of the branch being left`), or a file with the right content and another executable bit (`its
mode is not the one to be written`). Move the listed paths aside, or `chmod` the file to match, and switch again.

Where it says `differs, and the worktree's record says nothing was written here`, the record is the older `init`'s of the section above:
the file may be your branch's own, with your change. Move it aside, run the switch, and put your change back.

### `error: precondition not met: <n> file(s) are in the way of <ref>'s files: <path> (…); move them aside before <action> (nothing was written)`

`merge --into`, `branch create --from`, `sync seal`, `archive import --adopt` or `bundle import --adopt` was about to write the current branch's new files, and an
untracked file sits at one of those paths. Nothing was written. Move the listed paths aside and run the same command again. `bundle import --adopt` says it after `not adopted:` and exits `0`; it keeps the history as `remotes/<ref>`.

If the file appeared after the branch moved (another program wrote it in between), the message reads `<ref> was published, but <n> file(s)
are in the way of materializing it into the worktree: …; move them aside, then run prikk branch switch <ref> to finish`. The branch is
published; the switch writes the files.

### ``error: precondition not met: refusing to commit: <ref> is now at Block <block>, and this worktree was last written from Block <block>; …; run `prikk branch switch <ref>` …``

The branch moved and the worktree was not written from it: an `archive import`, a `sync seal` or a `merge` moved it, or you commit with
`--ref` onto a branch other than the one the worktree was written from. Committing now would record the files you did not receive as deleted,
or undo what moved the branch. The message lists the paths and ends with the command that brings the worktree up to date: run it, then commit
again. Where the worktree's record names the branch that moved, `prikk worktree-status` reports the state as `behind <ref>`. Where you
ran `commit --ref` for another branch, `prikk worktree-status` lists the files that branch has and the worktree lacks as `missing`, with no `behind` line.

The message names other ways where the switch would refuse:
- **You changed a file since:** keep a copy of your change, restore the recorded file with `prikk cat --path <file> --ref <block> --output <file>
  --force`, run the switch, put the change back and commit; or commit it where the worktree was last written, `prikk commit --ref <x>`, then
  `prikk seal --allow-no-audit --ref <x>`, and the switch goes through (the change then lives on `<x>`).
- **The branch's queue moved** (the message begins `<ref>'s queue holds <n> commit(s) this worktree was not written with`): run the
  `prikk seal --allow-no-audit --ref <ref>` it names first, then the switch.

### `error: precondition not met: refusing to materialize: <n> path(s) in the way: <path> (<why>); move them aside, or commit them on their own branch, and run the checkout again (nothing was written)`

`checkout --patch-materialize`, `--patch-materialize-delete` or `--snapshot-materialize` would overwrite the listed files. The reason is
`an existing file with different content`, `an existing file with a different mode` (the executable bit is your change; `chmod` it back, or
move or commit it) or `not a regular file`. Move the paths aside or commit them, and run the checkout again.

### ``error: precondition not met: refusing to materialize: <ref> does not have <n> file(s) this worktree was last written with, and this checkout would leave them for a later `commit` to record: <path>; …``

The checkout writes its ref's files and would leave the listed ones, which the ref does not have, for the next `commit` to record as yours.
Nothing was written. Run `prikk branch switch <ref>`, which moves to the branch and removes them; or `--patch-materialize-delete` where the
message names it; or move them aside and run the checkout again.

With no worktree record the message says `the current branch (this worktree has no record)`, and with an older `init`'s record `(this
worktree's record says nothing was written here)`: the current branch is taken as what is being left. The ways out are the same.

### `error: precondition not met: refusing to materialize: the commits queued for <ref> hold <n> file(s) its sealed tip does not, and this checkout writes the sealed tip: <path>; …`

A checkout writes the sealed tip, and the listed files are only in commits not yet sealed. Run `prikk seal --allow-no-audit --ref <ref>`,
then the checkout again. To take one file from the sealed tip without sealing, `prikk cat --path <path> --ref <ref> --output <path>`
(`--force` to replace a file that is there).

### `error: precondition not met: refusing checkout deletion because <n> candidate(s) are unsafe: <path> (<why>); nothing was written`

`--patch-materialize-delete` would delete files that no longer hold what history deleted: `current file bytes do not match delete
precondition blob <hash>`, or `current file mode does not match delete precondition mode <mode>`. Restore or move the listed files (a `chmod`
to the mode named), and run it again.

### `error: precondition not met: <path> changed during the checkout, so the worktree is partly written; …`

A file the checkout had checked changed before it was written, usually because another program wrote it at the same moment. The checkout
stopped part-way and marked the worktree interrupted. Move that file aside, then run the command the message names (the next section).

### ``error: precondition not met: worktree materialization was interrupted, so the worktree is not verified against its baseline and nothing can be committed; run `<command>` to finish it (…)``

A checkout or `branch switch` stopped part-way: a crash, a kill, or the change above. `commit` cannot tell a file you deleted from one the
stopped run never wrote, so it refuses and names the one command that finishes the run: `prikk branch switch <ref>`, `prikk checkout
--patch-materialize --ref <ref>` or `prikk checkout --patch-materialize-delete --ref <ref>`. `prikk status` prints the same command after
`interrupted materialization:`, `status --format json` carries it as `interrupted_materialization.routes`, and `doctor` warns
`PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`. `status` says to move aside any file the stopped run named, then run that command. Where a file you
changed is a file of the branch, the refusal `the worktree is not clean against <ref>: <path> (modified); a run stopped part-way: …` says to keep a copy of your
changes and put the file back as `<ref>` holds it (`prikk cat --path <path> --ref <ref> --output <path> --force`) before the command: a tracked file moved aside
reads as `missing`.

**Finish it first.** Until then, a switch or checkout of another ref refuses before it writes anything: `a switch of <ref> stopped part-way;
run … to finish it first, then run this command again`. So do `branch close` of the stopped run's ref, `rollback-draft --append-inverse`
onto it, and a `merge` or `sync seal` onto it from a worktree on another branch. A `checkout --patch-materialize` or `--snapshot-materialize`
over a stopped switch or `--patch-materialize-delete` refuses too, even of the same ref: those remove no file. A `merge`, `branch create
--from`, `sync seal` or `--adopt` import into the current branch finishes a stopped run of that branch instead: it writes the new tip in
full, removes what the tip lacks and clears the marker.

- **Where the marker names no target** (it was torn by the same crash), the commands named are the current branch's; both write its files
  again and clear the marker.
- **A marker left by an older prikk** names the non-delete checkout even where `--patch-materialize-delete` was stopped. Where that command
  refuses naming [files it would leave](#error-precondition-not-met-refusing-to-materialize-ref-does-not-have-n-files-this-worktree-was-last-written-with-and-this-checkout-would-leave-them-for-a-later-commit-to-record-path-),
  run the `branch switch` or the `--patch-materialize-delete` that refusal names.
- **A stopped `sync seal` onto the current branch** leaves the same marker. Run the same `sync seal` again, after `prikk unlock` for the
  lock it left ([Sync](sync.md)).
- **The current branch has no published history yet** (a first `bundle import --adopt`, a first `sync seal` or `branch create … --from` onto it, or an
  `archive import --adopt` that 0.68.0 or before cancelled, stopped). `commit`, `status` and `doctor` name `prikk branch
  switch <current branch>`. Where nothing was published, the switch says so, clears the marker and writes no file: run the stopped command
  again.
- A file `<name>.tmp.<pid>.<16 hex digits>.<32 hex digits>` beside a file the run was writing is prikk's own: see the next section.

### `error: precondition not met: refusing to commit: <path> is a temporary file … while writing <name>; delete it, or rename it if it is yours (nothing was written)`

prikk writes a worktree file through a temporary beside it, named `<name>.tmp.<pid>.<16 hex digits>.<32 hex digits>`, and a kill inside that write leaves
it. `commit` records nothing while a new file of that shape, or of the shape without the 16 hex digits (`<name>.tmp.<pid>.<32 hex digits>`), is there.
- **Run the stopped command again.** When it writes `<name>` it removes a temporary of that shape beside it that holds the start of what it
  is writing (an empty one included), and says how many. It never removes a file your history tracks.
- **One that is left** holds other bytes, or no later run wrote `<name>`. Delete it, or rename it if it is yours.

A temporary an older prikk committed as a new file is tracked; `prikk uncommit <patch-id>` takes it out while that commit is queued
([what older releases left](../reference/release-compatibility.md#what-older-releases-left)).

## Branches and refs

### `error: precondition not met: --target names a tag (tags/<t>); pass the block id it points at, or a branch ref`

`prikk tag create --target` was given another tag. A tag points at a block, never at a tag. Pass the block id (`prikk tag list` shows each
tag's block) or a branch ref. `prikk branch create --from` is the other way round: it accepts a tag and starts at the block it names.

### `error: precondition not met: ref <ref> does not exist in this repository`

The ref is not there: usually a typo, or a branch not created yet (`prikk branch list --all` shows what exists). The repository's own current
branch (`prikk status` names it) gets this message before its first `seal` from `branch create --from`, `tag create --target`,
`bundle export --ref` and `checkout --patch-plan`; `log`, `tree`, `cat`, `extract` and `branch switch` report that it has no published
history yet.

If the message goes on `; remotes/<ref> exists: received refs are read by …`, the name belongs to a received ref. Pass it as
`remotes/<ref>` to a command the message names. Since `<ref>` does not exist here, the message ends by naming the import that makes it a
local branch: `prikk bundle import --input <the bundle that carried it> --adopt` (or `prikk archive import … --adopt`). That import needs
the sealing key and your own maintainer key adopted here; when one is missing it refuses, or lands under `remotes/` again, and says
which `prikk trust maintainer add` to run.

### `error: precondition not met: remotes/<ref> is a received ref, and this command does not accept received refs; …`

Received refs (`remotes/…`, from `prikk bundle import` or `prikk sync accept`) are pointers this repository has not adopted. `log`,
`tree`, `cat`, `diff`, `extract`, `merge-evidence`, `merge-plan` and `bundle preview` read them; `checkout`, `inverse-plan`,
`rollback-preview`, `bundle export`, `branch create --from` and `tag create --target` do not. For a received branch the message ends with
the way to work on it, chosen by whether the local branch of the same name exists:
- it exists: ``and taken into heads/<name> by `prikk merge --allow-no-audit --into heads/<name> --from remotes/heads/<name>` (it finds the baseline itself: the newest block that both … reach)``,
  the whole command, which runs as printed ([Merge](merge.md) says how the baseline is found, for a first merge, a later one and a history with several newest blocks);
- it does not: ``heads/<name> does not exist here, so `prikk bundle import --input <the bundle that carried it> --adopt` (or …) makes it
  a local branch``.

A received tag gets neither.

### `error: invalid name: ref <name> is not a local branch ref; expected heads/<name>`

A bare name (`topic`) where prikk takes a full ref (`heads/topic`). `branch create`, `branch close`, `tag create` and every `--ref` take the
full form ([why](faq.md#why-is-it-headstopic-and-not-topic)). Run the command again with `heads/` (or `tags/`) in front. A `--ref` that is
neither a ref name nor a block id reads `log --ref "<name>" is neither a ref name (heads/…, tags/… or remotes/…) nor a block id …`.

### ``error: precondition not met: heads/<name> does not exist; run `prikk branch create heads/<name>` first``

`prikk branch switch` moves only to a branch that exists. Create it from the branch you are on with `prikk branch create heads/<name>`, then
switch. Where `create` would not work, the message says why and what to run instead:
- **`heads/<name> has queued commits and no published history yet`**: you committed to it and have not sealed. Run the `prikk seal
  --allow-no-audit --ref heads/<name>` it names, which publishes it, then switch.
- **`… and nothing is published to create it from; the queued commits belong to <ref>`**: run that ref's seal, then switch to it.
- **`… and the current branch <ref> is closed`**: `create` without `--from` has nowhere to start. Switch to an open branch, or `prikk branch
  reopen` the closed one.
- **`… and the current branch <ref> has no published history to create it from`**: use the form it names, `prikk branch create
  heads/<name> --from <published branch>`, then switch.
- **`… and the current branch cannot be resolved`**: fix the pointer first
  ([below](#error-precondition-not-met-prikkcurrent-branch-names-ref-which-does-not-exist-)).

### ``error: precondition not met: heads/<name> is closed; `prikk branch reopen heads/<name>` opens it again``

The branch was closed with `prikk branch close`, and the command would extend it: `seal`, `merge --into`, `sync seal`, `commit` (onto the
current branch or with `--ref`), `rollback-draft --append-inverse`, or `branch create` over the name. Nothing was queued or moved. Run `prikk
branch reopen heads/<name>` and the command again, or put the work on another branch. Where the closed branch is the current one, the
message goes on with the way to another branch. Every command that only reads still reads a closed branch.

`branch reopen` itself refuses (`cannot reopen <ref>: its history holds records this repository does not trust`) where a block in the
branch's history was sealed by a signer since removed from the trust store. The message quotes the first finding in `verify`'s words, and
`prikk verify` reports the same block. That is the repository's trust decision, not damage ([Trust](#trust)).

### ``error: precondition not met: the active WAL holds unsealed work for <ref>; seal it (`prikk seal --allow-no-audit --ref <ref>`) before switching to <ref>``

Unsealed work belongs to the branch it was committed on, and a switch would leave it behind. Run the seal the message names, then switch.
`merge --into`, `branch create --from`, `archive import --adopt` and `bundle import --adopt` say the same where they would move a branch that holds unsealed work.

### `error: precondition not met: refusing to switch to <ref>: its queue holds <n> commit(s) that change <paths>, which the switch would overwrite or delete on disk (nothing was written); …`

You committed onto `<ref>` from another branch (`prikk commit --ref <ref>`) and have not sealed. The files are on your disk, and the switch
writes `<ref>`'s sealed files, which do not hold them. Two ways out, both named in the message:
- `prikk seal --allow-no-audit --ref <ref>` publishes the commits and keeps your files; then switch.
- `prikk uncommit <patch-id>` takes the newest commit back out of the queue and leaves your files; the switch then asks for a worktree clean
  against the branch you are on. Where a switch or checkout was interrupted, `uncommit` refuses and the message names `seal` alone.

`merge --into` the current branch, `archive import --adopt`, `bundle import --adopt` and `branch create` of the current branch refuse the same
way: ``refusing: <ref>'s queue holds <n> commit(s) that change <paths>, which <action> would overwrite or delete on disk``. After the seal they
go through and write the branch without the queued files, which you then read from `<ref>` (`prikk cat --path <file> --ref <ref>`).

### `error: precondition not met: .prikk/current-branch names <ref>, which does not exist; …`

A command given no `--ref` uses the current branch, and `.prikk/current-branch` names one that is not there. Where the file does not hold
exactly one `heads/<name>` line and a newline, the message reads `.prikk/current-branch is malformed (<why>); …`. Nothing is damaged:
`prikk doctor` warns `PRIKK-DOCTOR-CURRENT-BRANCH` and `prikk verify` warns `current-branch pointer could not be resolved`, without failing.
Every command still works with `--ref` given.

Run `prikk branch switch heads/<name>` to a branch that exists and is open. Over a pointer it cannot read, the switch takes the files the
worktree's record names as the ones being left: it removes those the target lacks, replaces those it has differently, restores a missing one,
and refuses where you changed one (move it aside and switch again). With no record either, it writes what is absent and deletes nothing: read
`prikk worktree-status` before your next commit. Where no published branch is open, `prikk branch create heads/<new> --from heads/<name>`
makes one to switch to.

**In a repository with nothing published yet** (no sealed branch), the message names the way out that applies:
- **Nothing queued, or the queue is `heads/main`'s:** `prikk branch switch heads/main`. It writes the pointer and says ``the previous current
  branch could not be resolved; `.prikk/current-branch` now names heads/main``. Where the message names `prikk seal --allow-no-audit --ref
  heads/main` first, run that first.
- **The queue belongs to another ref:** run the `prikk seal --allow-no-audit --ref <ref>` and `prikk branch switch <ref>` it names. That
  seal needs an adopted maintainer key ([Setup and keys](#setup-and-keys)).
- **The queue is damaged or has lost its owner:** the message names the repair first (`prikk doctor --repair-wal-tail`, `prikk doctor
  --discard-damaged-commits` or `prikk doctor --restore-queue-target --ref <ref>`), then the switch.
- **No command repairs the queue:** the message says so. Keep the directory, run `prikk setup <new-dir>`, copy your files there and commit
  them again; the queued commits are not carried.
- **A switch marked interrupted:** the switch the message names finishes it.

`prikk init` run again also completes an empty pointer in a repository with nothing published.

### `warning [PRIKK-DOCTOR-CURRENT-BRANCH]: the current branch <ref> is closed`

`verify` says the same, as `warning: the current branch <ref> is closed: every command reads <ref>, and `commit`, `seal` and
`rollback-draft --append-inverse` refuse to write to it: …`. To write, run `prikk branch switch heads/<name>` to an open branch (`prikk branch
list` shows them), or `prikk branch reopen <ref>`.

### ``error: <block id> is a block id; `log` does not show history ending at a block -- …``

`prikk log --ref` takes a ref name and shows the publications that ref went through; a block can have more than one parent, so it has no
such chain. To read what a block holds, use `prikk show <block id>`, `prikk tree --ref <block id>` or `prikk cat --ref <block id>`. A block id
that names nothing here reads `block <id> is not in this repository`.

### `error: active WAL has no patch records to seal`

Nothing is queued: every commit since the last seal is published. Commit something first. Nothing was written.

## History and integrity

Under each finding it fails on, `prikk verify` prints a line `way out [<finding>]: …`. `prikk doctor` prints the same sentence as that
finding's recommendation. The sentence is one of three things:
- a command that clears the finding, after which `verify` exits `0`;
- the sound-copy sequence, for damage no command repairs in place ([Backup and Restore](backup-restore.md#restore));
- a statement that no command repairs it in place, followed by the sound copy. Where a command that looks relevant refuses, the statement
  says so.

Every `doctor` code, with what it means, is in the [Doctor Issue Catalog](../reference/integrity-recovery.md#doctor-issue-catalog). The
sections below are the messages a command prints on its own.

### ``the imported history did not replay cleanly at block <id>; run `prikk verify` ``

An adopting import (`archive import --adopt`, `bundle import --adopt`) prints this on stderr after its report, and exits `0`. The branch
is published and the objects are stored. Replaying the adopted history once, the import found a block whose state root is not the one it
signs, or a block it could not read. The blocks before it are confirmed; that block and everything after it are not. Run `prikk verify`:
it names the block and the cause. Then import again from a source with a good copy, or restore a backup ([Backup and
Restore](backup-restore.md)).

**0.71.0: a first adoption of a history that does not replay no longer gets this far.** `bundle import --adopt` of a branch new here, `archive import --adopt` of a ref new here and `merge` of a received branch judge the history by what `verify` checks before the first write, and refuse (`delivered-history-fails-verify`, exit `1`, nothing written). The same import **without `--adopt`** brings the history as a received branch: `prikk verify` then says *note: received history block … does not replay* and exits `0` (a block that no ref reaches at all, such as a plain import stopped before its pointer, is the same note without the words *received history* and without a ref to remove), `prikk cat --ref remotes/<ref> --path <file>` and `prikk extract --ref remotes/<ref> <dir>` read its files, and `prikk received remove remotes/<ref>` forgets the ref. **Two exceptions to "an import does not leave `verify` failing":** (1) in a repository where no maintainer key is adopted (made by `prikk init`, not `prikk setup`), `verify` exits `1` after any plain import (`PRIKK-TRUST-POLICY-INVALID`); the import says so, and adopting a key (`prikk trust maintainer add`) ends it. (2) An archive of a repository that has itself lost a blob its history needs (`archive export` said `not filtered: … is named and not held`; `archive verify` exits `0`, because it judges what the archive holds): a plain `archive import` of it exits `0`, `verify` exits `1`, and `prikk received remove` does not end it; importing a sound bundle or archive of the same history does. `--adopt` refuses it before the first write. The line above is what is left for a history the replay finds after it was adopted (a resumed archive import, say).

### ``error: integrity error: the history does not replay cleanly at block <id> (<reason>); run `prikk verify` ``

A `commit` that edits a text file needed the history behind it, and a block on that history does not replay to the state root it signs.
The commit refused and recorded nothing. A commit that edits no existing text file is not affected. Run `prikk verify`, which names the
block and the cause, then restore a sound copy as the previous section says.

### `error: integrity error: index entry for <id> resolves to an envelope with computed id <other>`

The object index points at the wrong record. The objects themselves are intact: every container holds whole, self-describing records. Run
`prikk doctor --repair-index`, which rebuilds the index from the containers and writes no container byte, then `prikk verify`.

### `error: integrity error: active WAL has a damaged record (damaged record at byte offset <n>; <k> sound record(s) follow it); …`

A record in the queue of unsealed commits is damaged, and sound records follow it. This is not a torn tail, so `prikk doctor
--repair-wal-tail` does not apply. Copy `.prikk/active/` aside before anything else: the sound records can still be read. `verify` also
prints the finding that applies, with its way out:
- for a damaged record that was acknowledged, run `prikk doctor --discard-damaged-commits --plan-only`, then the same command without
  `--plan-only`;
- for an earlier record that no longer matches the commit you were told had succeeded (``a record before the last acknowledged one … does
  not match the queued commit you were told had succeeded``), no command repairs it in place. Restore a sound copy.

Only sealed history travels in a backup: a commit still in the queue is made again there.

### `error: a queued commit you were told had succeeded disagrees with the WAL in a way the WAL's own sound prefix cannot explain`

The last queued commit, which `commit` reported as recorded, is damaged: a changed byte, not an interrupted write. `verify` adds
`acknowledged commits: sequence <n> is damaged`, and `doctor` reports `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE`.
`--repair-wal-tail` skips this session. Run:

```sh
prikk doctor --discard-damaged-commits --plan-only
prikk doctor --discard-damaged-commits
```

It saves the removed bytes to the recovery log, then removes the commit, and `verify` exits `0`. The plan says `this content may still be
in your working tree`: commit it again from there. `prikk doctor --recovery-list` shows the saved run, and `prikk doctor
--recovery-restore <run id>` undoes it. Where the acknowledgment record itself is damaged and the queue is sound, `doctor` warns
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

The plan lists each queued commit by its message and paths. The branch always comes from you:
- **With a readable commit record**, `--ref` must match it.
- **Without one**, `--ref` must be your current branch, unless you pass `--not-current-branch`: for commits made with `commit --ref
  <other>`, the refusal names both branches. A closed current branch, or one that cannot be read, needs the flag too.

A restore is final: a second one refuses. To undo a wrong one, run `prikk doctor --recovery-restore <run id>` with the run its output
names. If a stopped run left its lock, `prikk unlock` lists it ([Locks and crashes](#locks-and-crashes)). See [Active Ref
Metadata](../reference/durability-recovery.md#active-ref-metadata).

### `error: integrity error: the <file> has an incomplete tail at byte offset <n> (<m> byte(s) follow); …`

The file's last append was interrupted. The command refused before writing anything, its own objects included. Each file is refused by the
commands that would append to it:

| `<file>` | Refused by |
|---|---|
| `ref pointer index` | `seal`, `branch create`, `tag create`, `merge`, `sync seal`, an import with `--adopt`, `compact --pointer-index` |
| `ref log` | `seal`, `branch create` and the other commands that publish a ref |
| `ref pointer index's generation log`, and those of the received index and trust policy container | `compact` of that container |
| `trust key container`, `trust policy container` | `trust maintainer add` and `remove`, where they would append (format 8 and below) |
| `trust chain`, `trust witness`, `trust anchor` | a trust change in a repository of format 9 or above (`trust maintainer add`, `remove` and `retire`); the message ends `which truncates it (nothing was applied)` |
| `author key container` | a commit, rollback draft, `bundle import` or `sync accept` by an author key not yet recorded here |
| `received index` (also named `received-ref index`: one file) | `bundle import`, `received remove`, `compact --received-index` |

The log of work taken back has its own sentence, in *Sync and bundles* below.

**Every one names `prikk doctor --repair-tails`, then the command again.** It removes the incomplete bytes under the file's own lock,
saving them to the recovery log first; then the command runs, and `verify` exits `0`. A command that would append nothing (adopting a key already adopted, a commit by an author key already
recorded) is not refused. See [A Write Never Buries a Crash
State](../reference/durability-recovery.md#a-write-never-buries-a-crash-state-rfc-163).

### ``error: integrity error: ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index` ``

A record inside the pointer index, or in its generation log, is damaged: sound bytes follow it, or a complete record fails its check. Every
command that resolves a ref refuses, and `doctor` reports `PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE`. Run the two commands the message
names: the rebuild derives the index from the ref log and reads neither slot. Then `verify` exits `0`.

### ``error: integrity error: <container> has a damaged entry; no repair exists -- preserve the repository; the way out is a copy of this repository's own `.prikk/` directory from a backup taken before the damage``

A record inside the author key container (`author key container`), the trust key container (`trust key container`), the trust policy container
(`trust policy container`) or the received-ref index (`received-ref index`, the file the table above calls `received index`) is damaged. For the trust policy container a read of the policy itself
says `trust policy container has a damaged snapshot; …`, and ends `then re-apply every trust change made since that backup`. `verify` and
`doctor` print the same sentence, and **it names the ways out that were walked to `verify` exit `0` with the branch and its files back**: for the author key
container, a copy of `.prikk/`, or a new repository that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`) and then
`prikk archive import <archive> --adopt` of an earlier archive; for the two trust containers, a copy of `.prikk/`, or a new repository (`prikk init`) given
the trust record by `prikk trust import` of a `prikk trust export` file taken before the damage, and then `prikk archive import <archive> --adopt` (an
archive carries no trust record, so it cannot bring the trust back alone). **Trust first, then `--adopt`, and not a plain `archive import`:** a plain import
puts the history beside the branch (`remotes/heads/main`) and leaves `heads/main` empty, and `--adopt` into a repository that trusts no maintainer ends at
`verify` exit `1`. Older releases (0.48.0 to 0.69.0) said `run doctor for diagnosis` here, and `doctor` said it back. These files cannot be derived from anything else in the repository, so no command repairs them, and `--repair-tails` refuses
interior damage. Keep the repository as it is, and copy the whole `.prikk/` directory back from a backup taken before the damage; for the
trust policy, re-apply every trust change made since. Restore the whole directory, not one file: the two slots and their generation log are
one set.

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
  `--trust-policy`). It prints what each slot holds (for the trust policy, the keys one slot trusts and the other does not), and you choose.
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
missing` or `lifecycle replay: blob <id> required for a state effect is missing`. The way out is the same `bundle import` again, with the
same bundle: objects are content-addressed, so it writes only what is missing. `doctor`'s repairs do not clear this.

### `warning: object <id> references missing <role> <id> -- re-run the import if you still have the bundle; otherwise it is harmless`

The same dangling reference, from an object nothing committed reaches: an unreferenced remnant (`PRIKK-DOCTOR-UNREFERENCED-REMNANT`).
`verify` exits `0`, and nothing needs to be done. Re-running the import makes it whole. Reachability is computed afresh on every run, so a
remnant that something later reaches becomes the error above.

### `unreached content: <n> object(s) (<p> patch(es), <b> blob(s)[, <t> tag(s)]) that nothing reaches -- …`

`verify` prints this, and `doctor` as `info [PRIKK-DOCTOR-UNREACHED-CONTENT]`. Patches, blobs or tags that no ref, queued commit or pending patch
reaches (a tag count, `, <t> tag(s)`, follows the blob count when a tag is among them): what `prikk uncommit`, `received remove`, a rolled-back block, discarded commits, or a refused or interrupted import leave. Nothing
was published under them. It is a count, `verify` exits `0`, and nothing is wrong. Committing the same file again reuses its blob. `prikk
verify --format json` lists each under `unreached_objects`. A block or ref-state that nothing reaches has its own `warning:` line.

### `warning: patch <id>: a path in it is outside what this version …; nothing this archive carries reaches it …`

`archive verify` found a patch whose path this version refuses, and no ref the archive carries reaches it. The archive is consistent:
`archive import` accepts it, and the receiving repository's `verify` passes. Where a carried ref does reach such a patch, `archive verify`
and `archive import` refuse the archive and name the path. Read that history with the prikk that wrote it.

### ``warning: the snapshot of Block <block> failed validation (…); this report replayed the whole history instead -- run `prikk verify` ``

A read-only report (`checkout --patch-plan`, `diff --from` or `tree`, for example) found a snapshot that fails validation. It replayed the whole
history instead, so its output is what it would have been with no snapshot. A snapshot that fails is damaged or was tampered with. Run `prikk
verify`, which names the block and the finding.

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
Model](../reference/trust-threat-model.md). The adoption refusals at setup are under [Setup and keys](#setup-and-keys).

### `error: precondition not met: cannot <command>: the history of <ref> holds records this repository does not trust (<n> finding(s); the first, <finding code>: …). Ways out: …`

`seal`, `sync seal`, `merge`, `branch create`, `tag create` and `sync adopt-tag` build only on history the repository trusts. Nothing was
written. Usually a key that signed the history was removed (`trust maintainer remove`). The ways out depend on the first finding's kind,
and the message gives them in the order that works:
- **The key was removed by mistake, or its holder left:** add it back with its original public key (`prikk trust maintainer add`), then
  `prikk trust maintainer retire` it. A retired key's earlier work keeps verifying, and what it signs next is refused. Then run the
  command again. In a repository with no trust chain (format 8 and below, `prikk format show`), `retire` needs `prikk format upgrade`
  first, which refuses while `prikk verify` fails. The message then names the order: add the key back, `prikk format upgrade`, retire the
  key, run the command again. A key that was retired under another id is not added back (`add` refuses it and says so): take the way below.
- **The key was compromised:** do not add it back. Start a new branch from the block the message names, the newest one whose whole history
  this repository trusts: `prikk branch create heads/<new> --from <block>`, then `prikk branch switch heads/<new>`. Where no such block
  exists, the message says so and names no command.
- **A key that signed past its retirement point** (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`): a retirement is not undone. Start a new branch
  as for a compromised key.
- **A record nobody signed** (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`; the ways out begin *the record carries no maintainer signature, so no change of keys makes it count*. The
  finding's own words, *has no trusted MAINTAINER signature*, are also what a removed key's record says, which the first way out above answers): no key can be adopted that makes it count (0.71.0: `verify` no longer says
  *adopt the key that signed it*). Where only a `remotes/…` ref reaches it, `prikk received remove <ref>`; where a local branch or tag reaches it, `branch close` does not end the finding: restore
  `.prikk/` from a copy taken before the record arrived, or make a new repository and bring a sound archive or bundle into it with `--adopt`.

If `seal` refused and you start a new branch, your queued commits belong to the old one, and `branch switch` will not leave them. Take them
back first with `prikk uncommit <patch-id>`, newest first (`prikk status --format json` lists them), then switch and commit again. Your
files stay.

A write that has to judge the whole history again, after the trusted keys changed or an upgrade, first prints `note: judging the whole
history this write builds on (…); the time grows with the number of blocks and with the number of key retirements`. It gives no
fixed rate: the cost is the history times the retirement points the walk meets, so a long history with many retirements takes longer than
a long history with few.

### `error: cannot reopen <ref>: its history holds records this repository does not trust (<n> finding(s); the first, <finding code>: …). Ways out: …`

`prikk branch reopen` judges the branch's whole history the way `prikk verify` does. Nothing was written. The ways out are the previous
section's, by the first finding's kind:
- `PRIKK-TRUST-PUBLICATION-UNTRUSTED`, from a removed key: add it back and retire it, or, for a compromised key, leave the branch closed and
  start a new one from the block the message names.
- `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`: start a new branch from the point's block and close the stopped one (the way on in place, [below](#prikk-trust-signed-after-retirement-a-key-signed-after-its-point)).
- `PRIKK-TRUST-PUBLICATION-UNTRUSTED` on a record with no maintainer signature, or `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE` (the
  record was damaged or altered): restore `.prikk/` from a sound copy, or start a new branch.

### `moving a retired key's point earlier needs repository format 11`, and the other refusals of a retired key's point (0.69.0)

`prikk trust maintainer retire --key-id K --at <ref>=<block>` of a key that is retired already **moves its point earlier**, and the record that does it
exists in repository format 11 only. Each refusal below is its own entry, under its message; nothing was written by any of them:

- [*moving a retired key's point earlier needs repository format 11*](#moving-a-retired-keys-point-earlier-needs-repository-format-11-prikk-format-upgrade---to-11-): the repository is at format 9 or 10.
- [*cannot move K's point to the place --at names*](#cannot-move-ks-point-to-the-place---at-names-it-is-not-before-the-point-k-has-now), and *nothing to do: K's point is already where --at names it*.
- [*cannot retire K: K was already retired by transition N*](#cannot-retire-k-k-was-already-retired-by-transition-n-and-retire-without-at-).
- [*cannot adopt K: this public key is adopted as \<id\>, and K was removed earlier*](#cannot-adopt-k-this-public-key-is-adopted-as-id-and-k-was-removed-earlier).
- [*this repository's trust chain holds a record kind this prikk does not know*](#this-repositorys-trust-chain-holds-a-record-kind-this-prikk-does-not-know--it-was-written-by-a-newer-prikk-upgrade-prikk-before-restoring-or-changing-anything-here).
- [`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`](#prikk-trust-signed-after-retirement-a-key-signed-after-its-point), what `verify` says after a move.

**It is one walk:** retire at the earlier point (the upgrade first, if the repository is at 9 or 10), then the way on once, from the new point. The way on is not needed before the upgrade, and the point K had meanwhile is not the one to walk from.

### ***moving a retired key's point earlier needs repository format 11: `prikk format upgrade --to 11` …***

The repository is at format 9 or 10. Run
`prikk format upgrade --to 11` (it verifies first, and writes the marker and the replay-verified cache its verify writes, nothing else). **It is not refused for findings of what keys signed**, so the repository whose `verify` fails for the theft you are containing can be upgraded and the point moved; its line says `prikk verify` still reports those findings. It still refuses a damaged or newer chain, a lost marker, and damage in objects or refs: `prikk verify` says which. **A prikk older than 0.69.0 then cannot open the repository** and
says `unsupported format version: 11`: upgrade that prikk, do not restore a copy. `trust import` of a record that holds the move into a format 9 or 10
repository is refused the same way, before any write.

### `cannot move K's point to the place --at names: it is not before the point K has now`

A point only moves earlier. `prikk trust maintainer list`
shows where it is now; name a block of the same ref before it, and only refs the present point names. (`nothing to do: K's point is already where --at names it`, exit `0`, is not a refusal: there is nothing to move.)

### ***cannot retire K: K was already retired by transition N, and retire without --at …***

A retired key has a point already; `--at` names the earlier
one (with `prikk format upgrade --to 11` first where the repository is at format 10). Only a repeat of the retirement that is the newest trust record
is not refused: it writes nothing and prints `retired maintainer key` again, with the same trust tip. `remove` of a retired key is refused for the same reason and
names `--at`.

### `cannot adopt K: this public key is adopted as <id>, and K was removed earlier`

`add`, `rotate --to` and `trust apply` of either: one public key is
adopted under one key id, so the id that was removed cannot be added back while another id holds the key. `retire` or `remove` the id that holds it
first (what that id signed stops verifying, which the plan says), then add the removed one.

### ***this repository's trust chain holds a record kind this prikk does not know (…): it was written by a newer prikk; upgrade prikk before restoring or changing anything here***

`verify` and `doctor` print `PRIKK-TRUST-CHAIN-NEWER` (exit `1`); a marker above the newest format (13, for example) reads *unsupported format version: 13; this repository may have been written by a newer
prikk …*, with no code. The repository is not damaged. Use a prikk that knows the record or the format
([release compatibility](../reference/release-compatibility.md)); a restore from a copy would throw away sound work.

### `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`: a key signed after its point

After a move, `prikk verify` fails for a ref whose history passes through an object K signed after the new point
(`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`, naming the point and the transition that moved it). The way on is **in place**: `prikk branch create heads/<new> --from
<the point's block>` under an adopted key, `prikk branch close <ref>` for each ref that holds the stopped work, and `prikk diff --from <the point's block>
--to <the old tip>` to read what came after it. Commit on the new branch only what you trust: a change made in a stopped block (a thief's, if the key was
stolen) is not on the new branch unless you commit it.

### `PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD`, or *… is not held here, so it cannot be ruled out that the point reaches it* (or *this repository does not hold … which the point names*)

A key was **retired** at a point, and this repository does not hold everything the point names. **Nothing is damaged, and the finding is not that the key signed after its point**: whether the point reaches the object is **not known here**, which is not *no*, and the signature does not count until it is known. The finding **names the ref that is not held, with its block** (*`heads/wip at <block>` is not held here*). A retirement names **every local branch** of the repository that retired the key, so a private branch you are never given is ordinary.

**Two ways on, in this order.**
1. **If you are to have that branch** (or the trust record came before the history, as a follower's usual order has it): import a delivery that holds it, a bundle with `--with-ref-log` or an archive, from whoever sent you the trust record or anyone who holds that history: `prikk bundle import --input <file> --adopt`, or `prikk archive import <file> --adopt`. No key of yours is needed. `prikk verify` judges the object again with the history the point names. When **none** of the point's refs is held, this is the whole answer.
2. **If it is not a branch you are given, or whoever retired the key says so, treat the object as signed after the retirement**, which is the finding `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` above, with the way on it has: a new branch from the point, the old refs closed, what came after the point read before it is committed again. **Do not wait for a delivery that will not come:** the object stays refused until you do one of the two.

(`prikk trust maintainer list --format json` holds the point, as `tip_block` under `point` of the key's `retire` entry in `chain`.) Where every ref of the point *is* held and the point does not reach the object, the finding is `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`, above, and for history that only `remotes/…` reaches `prikk verify` says the key was retired, the point does not reach it, and `prikk received remove <ref>` forgets it (a retired key is not adopted again).

### `way out [a publication's signing key is not adopted]: adopt the key that signed it …` (`verify`, `doctor`: `PRIKK-TRUST-PUBLICATION-UNTRUSTED`)

A record is signed by a key this repository does not adopt, or has removed. The sentence names `prikk trust maintainer add --key-id <id>
--public-key <hex>`, then `prikk verify` again. A key that was removed stops counting for everything it signed, and adding it back with its
original public key restores it. A public key is adopted under one key id only, so a key already adopted under another id signs as that id, and
a retired key is not adopted again (`prikk trust maintainer list` shows both). `doctor` does not adopt keys or repair signatures.

### `way out [a stored record carries no maintainer signature]: nobody signed this record …` (`verify`, `doctor`: `PRIKK-TRUST-PUBLICATION-UNTRUSTED`)

Nobody signed the record, so no key can be adopted that makes it count, and no `prikk trust` command changes that. `prikk bundle export` and
`prikk archive export` never write such a record: the file it came in was damaged, or was not made by prikk. What to do depends on what reaches
it: where only a `remotes/…` ref does, `prikk received remove <ref>` ends the finding; to hold the real history, make a new repository, give it
this repository's trust record (`prikk trust export <file>` here, `prikk trust import <file>` there) and bring a sound archive or bundle into it
with `--adopt`; where a local branch or tag reaches it, restore `.prikk/` from a sound copy taken before the delivery.

### `way out [the trust chain is damaged]: the trust chain is damaged, and nothing repairs it automatically …` (`PRIKK-TRUST-CHAIN-BROKEN`)

Repairing it would change what is trusted, so no command does. The way out is the sound-copy sequence ([Backup and Restore](backup-restore.md#restore)):
start from a copy of this repository's own `.prikk/` taken before the damage, run `prikk verify` on that copy, and re-apply the trust changes made
after that copy with `prikk trust maintainer add --key-id <id> --public-key <hex>` and `prikk trust maintainer remove --key-id <id>`. Until then every
command that reads or writes the adopted set refuses.

### `set-aside [PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE]: <kind> <id>, signed by <key id>, which does not count here, is reached only by closed branches (<ref>): set aside, still readable (…); writers refuse to build on it`

Not a failure in itself: a key you removed or retired signed records that only a closed branch holds. `prikk extract --ref <ref> <dir>`
reads its files, and nothing builds on it. If the key was removed by mistake, add it back and retire it; `prikk branch reopen` then works.
If `verify` fails on such a record instead, something open still reaches it: an open branch, a tag or a received ref (`prikk branch list
--all`, `prikk tag list`).

### `error: precondition not met: maintainer key id <id> is already adopted with a different public key. …`

`prikk trust maintainer add` refuses a second public key under an id already adopted. A removed id reads ``maintainer key id <id> is not
currently adopted (it was removed), but it stays bound to the public key it was first adopted with, …``: removing an id takes it out of
the adopted set, not out of the record of which key it belongs to. An id travels in every signature, and a changed key under a familiar id
is what trust on first use exists to catch. Re-adding the id with its original key works. For another key, its maintainer signs under a
distinct id (a key made by `prikk key generate --out <path>` has one; on Windows, `prikk key generate`, saved as it prints), and you adopt that id. With `--format json` the `refusal` is
`maintainer-key-id-adopted-with-different-key` or `maintainer-key-id-bound-to-removed-key`.

`prikk doctor` warns `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED` for a repository made by 0.67.0 or earlier that holds **one key under two ids**, one of which was retired or removed: *the key of X was retired by transition N, and it is still adopted as Y*. Retiring or removing X ended only that id; the key still seals as Y. The recommendation is the command that stops it: `prikk trust maintainer retire --key-id Y`, or `remove --key-id Y` (`--plan-only` first), or, where Y holds the only adopted key, `prikk key generate --out <path> --role maintainer` (on Windows `prikk key generate`, saved as it prints) and `prikk trust maintainer rotate --from Y --to <its id> --public-key <its public key>`. Both ids adopted is not a finding: `prikk trust maintainer list` marks the key on each row.

The refusal for the other direction, **a public key that an id holds already**, reads `cannot adopt <id>: this public key is already adopted, as <holder> …`, `… was retired as <holder> by transition N, and a
retired key is not adopted again, under any id …` or `… was adopted as <holder> and removed …`; the `refusal` is `maintainer-key-bound-to-another-id`. A public key is adopted under one key id, ever. The sentence names the way
out: an adopted key signs as its id; a retired key is replaced by a new one (`prikk key generate --out <path> --role maintainer`, or on Windows `prikk key generate`, adopted under its own id); a removed key is added back as the id that held it. A key retired under any id is not adopted again, under the id that holds it itself either.

### `error: precondition not met: ref-state <id> carries a MAINTAINER signature by adopted key <id> that does not verify: … -- a forgery, or another maintainer using the same key id; …`

`bundle import` or `archive import` found a record signed under a key id you adopted (*by retired key \<id\>* where the key was retired), with a signature that key does not verify.
The delivery is forged, or its maintainer is someone else using the same id, most often a label such as the legacy `maintainer`. Nothing
was written. `prikk bundle preview` shows it first (`would refuse: forged-publication-signature`, and the id `invalid`). If it is another
maintainer, they sign under a distinct id and you adopt that one.

### `way out [a publication signature did not verify]: a signature that does not verify cannot be answered by a key: …` (`verify`, `doctor`: `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`)

An object carries a MAINTAINER signature under a key id this repository adopted, or retired, and the signature does not verify against that key (*by adopted key \<id\>* or *by retired key \<id\>*). **No `prikk trust` command changes it**: adding a key does nothing for a key that is adopted
already, a retired key is never adopted again, and importing the honest history there does not mend it. Which way out is yours depends on what reaches the object (`prikk branch list --all` shows the `remotes/…` refs; if `verify` still exits `1` after the first way below, a local branch or tag reaches it):

- **Only a `remotes/…` ref reaches it:** `prikk received remove <ref>` ends the finding (`verify` exits `0`). The object stays stored, under the id the honest one has, so **the repository still cannot take that history**: the honest archive or bundle imported here is accepted, its sound signature is dropped, and `verify` exits `1` again.
- **To hold the real history:** make a new repository (`prikk init` in a new, empty directory), give it this repository's trust record (`prikk trust export <file>` here, `prikk trust import <file>` there), and bring a sound archive or bundle in with `--adopt` (a bundle made with `prikk bundle export --with-ref-log`, where the new repository has no key of its own). `verify` exits `0` and the branch is local.
- **A local branch or tag reaches it:** restore `.prikk/` from a copy taken before the delivery that brought it ([Backup and restore](backup-restore.md)).

A delivery that carries such a signature is refused before its first write by this prikk (`forged-publication-signature`); the repository this sentence is for is one an earlier prikk (0.61.0 to 0.69.0) let it into.

### `error: precondition not met: <type> <id> would carry at least 5 counted signatures, above the limit of 4 per object …`

An import or accept would put more than four counted signatures on one object (`archive import --adopt` also counts the `RefUpdate`s of the ref log it republishes). It is refused whole, and nothing is written. A MAINTAINER
signature by a key adopted here is not counted, so the limit applies only to signatures this repository has no reason to trust. Ask the
sender which signatures the object should carry.

### `warning: this format-9 repository holds the trust chain's anchor (.prikk/anchor/trust.container), which format 9 holds the chain to and never adds to: …`

`doctor` reports it as `PRIKK-DOCTOR-ANCHOR-NOT-READ`. Both exit as they would without it. The marker says 9, the anchor is there, and the
chain agrees with it. Format 9 checks the chain against the anchor but never extends the anchor, so what is appended from here on is not
covered. A `format upgrade` to 10 stopped before it wrote the marker, or the marker was written back to 9 (by hand, or by restoring
`.prikk/FORMAT` from an older copy). Run `prikk format upgrade`: it reports `upgraded from 9 to 10`. Where the chain disagrees with the
anchor, the refusal is `PRIKK-TRUST-CHAIN-BROKEN`'s instead.

### `info [PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED]: the trusted-history cache (.prikk/cache/trusted-history.v1) is damaged: it stops nothing and grants nothing, and verify does not read it`

Not a failure: the cache only saves a write from judging the same history again. `prikk doctor --rebuild-caches` removes it
(`--plan-only` first), and the next write judges the history once and keeps it again.
- **Where the note says the path holds a directory** (or a symbolic link): prikk did not write it and will not remove it. Move it out of
  the way; until then, no write keeps what it judged.
- **Where it says the path could not be inspected:** make `.prikk/cache` and the file readable to prikk, then run `--rebuild-caches`
  again; it refuses until then and removes nothing.

### `trust-record-exists: … an import of another file was started here and not finished (.prikk/trust/import.journal names it …)`

A `trust import` was killed part-way, and the fresh repository you are importing into still holds its journal, which names the file by the
SHA-256 of its bytes. `prikk doctor` warns `PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`, with the hash. Nothing else was written to it. Either
complete the import with the file whose hash is named (`prikk trust import <file>`), or start again in a new repository (`prikk init
<new-dir>`) and import there. Do not remove the journal by hand: the partly written record would then refuse every file.

## Sync and bundles

### ``error: precondition not met: bundle import: this delivery classifies as `rollback` against remotes/<name>'s current pointer -- refusing rather than silently rewriting received history; …``

`bundle import` and `archive import` compare a delivery with the received pointer it would replace, and refuse one that is a `rollback`
(older than what you hold), `diverged` (both sides moved) or `does-not-connect` (no shared history). Nothing was written, and nothing is
wrong with your repository: the delivery does not extend what you have. If you want it anyway (restoring an older backup, say), pass
`--allow-non-fast-forward`.

### ``not adopted: heads/main (RefState …) and this bundle (RefState …) both advanced from RefState …, so neither holds the other; the history is kept as remotes/heads/main …``

`prikk bundle import --adopt` did not move the branch (exit `0`): the bundle and your branch each added states after one shared state, so neither extends the other. The delivery is kept under `remotes/heads/main` and nothing else was written.
**With a maintainer key here,** the sentence names `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main`; **if the other repository has a maintainer key of its own** (since 0.71.0) `prikk bundle import --adopt` of your `--with-ref-log` bundle there moves its branch to your merge by one state of its own (*moved to block …*), with no new repository; **if it has none,** the merged branch is one chain that the other maintainer follows from a new repository
(the same import there). **Without one,** the sentence says the other maintainer does the merge, in a new repository, and sends you a `--with-ref-log` bundle that this repository adopts.
What the other side sees is in [Following One Branch From a Shared Place](shared-branch.md#when-the-delivery-holds-your-tip-the-branch-moves-by-one-state-of-its-own).

### ``not adopted: … sealing it signs, which needs a maintainer key this repository does not have: whoever holds one runs `prikk seal …` here before adopting …``

The same import, on a repository with no maintainer key that can sign (made by `prikk init`, or its seed is not here), found **unsealed work** for the branch, a **dirty worktree**, or a **closed branch**. A sentence that named `seal`, `commit` or `branch reopen`
as your way would name a command that signs and refuses here, so it says who runs it: whoever holds a maintainer key, in this repository. For a dirty worktree the way is to restore those files (`prikk worktree-status` lists them). Nothing was written.
[The table](shared-branch.md#when-an-import-does-not-move-the-branch) lists each case with and without a key.

### `error: precondition not met: this bundle carries no ref-log records and this repository has no usable maintainer key of its own: …`

Adopting a bundle with **no ref-log records** (a plain `bundle export`) means signing one record per new state with your own key, and this repository has no key that can sign. Nothing was written. Either ask the sender to
export again with `prikk bundle export --ref heads/main --with-ref-log --output <file>` (then no key of yours is needed), or create and adopt one (`prikk setup`; `prikk key status --role maintainer` says what is missing).

### `ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG] … a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again …`

An adopting import was stopped after the branch's pointer moved and before its log did. **With a maintainer key,** `prikk ref complete heads/main` finishes it. **Without one it cannot** (it signs), and the sentence names the way: **run the same import again,
with the same bundle or archive**; it finishes the publication from the bundle's record, signing nothing, and goes on. A stopped import leaves locks, and the rerun is then refused with *lock conflict*: clear them
(see *lock conflict* under [Locks and crashes](#locks-and-crashes); a killed import can leave several, each cleared on its own) and run the import again. The whole order is in [Following One Branch From a Shared Place](shared-branch.md#an-import-that-was-stopped).

### `error: precondition not met: this <bundle|archive> declares repository format <n>, and this repository is format <m>; …`

The bundle or archive comes from a format-8 or later repository, which may hold non-ASCII paths, and this repository is format 6 or 7, which
cannot. Every artifact from format 8 or later declares 8, even with only ASCII paths. Nothing was written. Run `prikk format upgrade`, as the
message says, then import again. The upgrade verifies the repository first, and there is no downgrade: the message says that a prikk older
than this one cannot open the result. `bundle preview` refuses the same way; `bundle verify` and `archive verify` need no repository and pass. With
`--format json` the `refusal` is `repository-format-too-old`.

### `error: … declares repository format <n>, which this build does not know how to read; … so this is not damage -- …`

The bundle or archive names a format this prikk does not know: a newer prikk wrote it, and its checksum is sound. Use a prikk that knows the
format, or export again from a repository this prikk reads. With `--format json` the `refusal` is `outside-version-rule`.

### `error: integrity error: existing container record for <id> differs from candidate -- this repository is format 6, …`

You were sent an object you already hold, carrying signatures yours does not: a second signer of the same patch or block. A format-6
repository holds one record per object, so it cannot keep both. Run `prikk format upgrade`, which moves the repository to format 10 (where
the signatures merge into one object), then repeat the import or accept.

### `error: integrity error: patch-exchange accept: object <id> changed between validation and writing -- <done> of <total> objects were already written, …`

`sync accept` reads the artifact twice: once to validate every object, once to write it, checking each frame against the first read. The
file changed between the two reads (a copy still being written, a sync tool, an editor), so the changed object was refused before it was
written. The objects written before it were validated first and can stay. Run the same `sync accept` again once the file is stable; stored
objects are skipped. If another tool is touching the drive, copy the artifact to a local path first.

### `error: precondition not met: sync seal <ref>: claim <id> builds on block <id>, which <ref> does not reach …`

The claim was made on top of a block that `<ref>`'s tip does not reach: `<ref>` has no history yet, is behind, or is on another line.
Sealing would drop the history the claim was made on, so nothing was written. The message names the next step:
- **A local branch holds that history:** `prikk branch create <ref> --from <branch>` (for an existing `<ref>`, a new branch from it), then
  the same `sync seal`.
- **`<ref>` exists here, and no branch here holds that history** (two machines that both worked on `<ref>` and took each other's work with `sync seal`):
  the message says *`<ref>` exists here* and names a bundle and a merge, in each direction: `prikk bundle export --ref <ref> --output ../branch.bundle` on the other
  machine, `prikk bundle import --input ../branch.bundle` and `prikk merge --allow-no-audit --into <ref> --from remotes/<ref>` here, then the same the other way round
  (with `../branch-back.bundle`). The files are beside the repository, not in it: a bundle left in the worktree is committed with the next commit. The whole walk, with its output, and what a conflict looks like, is in [Working on More Than One
  Machine](more-than-one-machine.md#6-when-both-machines-worked-at-the-same-time). An older prikk (0.69.0 and before) printed `prikk branch create <ref> --from
  <that-branch>` here instead, which answers *branch `<ref>` already exists*.
- **The claims for that history are already accepted here** (`prikk sync pending` lists them): the message names them in order, one `prikk
  sync seal <ref> --claim <id>` each. Run them, then the refused command.
- **Neither, and `<ref>` does not exist here:** carry the branch it belongs to first (`sync have`, `sync build`, `sync accept`, `sync seal`), then create `<ref>` from it (the message gives each command, with its files beside the repository: `../have.bin`, `../art.bin`, `../claims.txt`; 0.69.0 printed these three bare, which writes them into the worktree, where the next `commit --from-worktree` records them).

See [Sync](sync.md).

### ``error: integrity error: the log of work taken back (`.prikk/unaccepted.container`) …``

*(Repository format 12, 0.72.0.)* The file that remembers what `prikk sync unaccept` took back is not whole. Reading it as *nothing was taken back* would bring withdrawn work back into the pending list, into a seal and into the next archive, so what prikk does depends on what is wrong with it. Which sentence you have says which way out:

- **`… ends in an incomplete record (N byte(s): a sync unaccept or sync accept was stopped while it wrote) …`:** only the commands that append refuse: `sync accept` and `sync unaccept` (and `doctor --unaccept-all`, which names the same way out). `sync pending`, `sync seal --claim`, `archive export` and `verify` read the complete records and leave the tail alone, and `verify` exits `0`. Run `prikk doctor --repair-tails`. It removes the incomplete bytes, saving them first, and loses nothing that was taken back (an incomplete record is a step that did not happen); then run the command again.
- **Damaged inside, or the file is missing** (at format 12 a missing log is damage): **`sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept` and `archive export` refuse, and `verify` exits `1` and names it.** `show`, `commit`, `seal`, `log` and the bundle commands do not need the file and go on (`show` says it is not known whether an accepted patch is still accepted). `prikk doctor --unaccept-all --plan-only` lists the claims and patches and writes nothing; `prikk doctor --unaccept-all` sets the damaged file aside (it names where) and writes a new log that takes back **every** accepted claim whose patches no block holds. The cost: **accepted work that you still wanted is no longer pending either.** `prikk sync accept <artifact>` of an artifact that carries it brings it back (the same one, or a later one from the same branch), so keep the artifacts. Over a log that is sound it refuses, naming `prikk sync unaccept`.

## Locks and crashes

What a lock is, what each platform records about its holder, and what a power loss leaves are in [Concurrency and
Locking](../reference/concurrency-locking.md). How an interrupted publication is finished is in [Ref Pointer and Ref Log
Recovery](../reference/durability-recovery.md#ref-pointer-and-ref-log-recovery).

### `error: lock conflict: <kind> lock already exists: <path> -- its holder, pid <n>, appears to be running: wait for that process to finish, then run the command again`

Another prikk process is writing this repository and is still running. A writer waits for it first, up to 5 seconds, and says on stderr
after one second what it is waiting for; the refusal then ends `(waited 5 s: pid <n> still appears to be running)`.
`PRIKK_LOCK_WAIT_SECONDS` sets the wait: a whole number of seconds from `0` (none) to `300`. Any other value (`off`, `0.5`, an empty value, `301`) makes a writer
that would have waited refuse at once, and the refusal ends `(not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "<value>")`.
Wait for that process to finish, then run the command again. `prikk unlock` lists the lock as `appears running -- do not clear`, and refuses to clear
it unless `--force` is given (`--force` can corrupt what that process is writing).

### ``error: lock conflict: <kind> lock already exists: <path> -- run `prikk unlock` to list held locks, or `prikk unlock --lock <path>` to clear one once the process that held it is confirmed gone``

A prikk process that was writing died, or its holder cannot be judged, and its lock file is still there. `prikk unlock` lists every held
lock with the recorded pid, start time and liveness, and `prikk doctor` reports each as `info [PRIKK-DOCTOR-HELD-LOCK]`. A killed command
can leave more than one lock (the session's and the object store's, for a commit): `prikk unlock` lists them all. For each one, once you
have confirmed its process is gone:
- **`does not appear to be running`:** `prikk unlock --lock <path> --yes` clears it. That is still not proof, so confirm it yourself. When one process left several (the listing says *N of these were left by one process (recorded pid P)*), `prikk unlock --pid P` clears all of them after asking once; it refuses, and clears nothing, if any of them does not read *does not appear to be running*.
- **`unknown`** (another PID namespace or machine, an older prikk, or a body that is empty or cut short, which a writer killed while
  creating its lock leaves): `--yes` refuses, naming `--force`. `prikk unlock --lock <path> --force` clears it, and can corrupt what a
  live process is writing.

A killed `bundle import --adopt` or `archive import --adopt` can leave **several** (six were measured for one killed import); clear each, then run the same import again.
Then run what the stopped command left due: the same command again, or what `prikk status` or `prikk doctor` names (for a stopped
checkout). The three liveness words are defined in [Concurrency and
Locking](../reference/concurrency-locking.md#what-the-three-liveness-words-mean).

### `error: precondition not met: another command is publishing <ref> (pid <n>, from its lock); run this command again when it finishes`

Another command is between the two writes of a publication: it has written the ref's pointer, not yet its log record, and its process is
running. Nothing was written. A writer waits for it first, as for a lock, and then ends `(waited 5 s: the other command is still
publishing)`. Run the command again when the other one finishes. `prikk ref complete <ref>` refuses the same way, and `prikk verify` reports
`PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` as information. Where the publisher is gone, the message is the interrupted-publication one below,
and it adds what was found about the lock left on disk.

### `error: precondition not met: the pointer and the log of <ref> disagreed when this command checked and agree now; run this command again`

Another command's publication of `<ref>` was between its two writes when this one looked, and had finished by the time the refusal was
worded. Nothing is wrong and nothing was written. Run the command again. If it refuses with the same words every time and no other prikk
command is running, run `prikk verify`.

### `error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published`

Something other than this command renamed, replaced (with an empty directory or a symbolic link) or removed a directory under `.prikk`
that the command had open: a backup or sync tool, a script, a person. The command noticed before it would have published, and wrote no
ref, pointer or queue entry. Run the command again. Then run `prikk verify`: if the moved directory was one of the containers
(`containers/patch`, `containers/block`, …), the move itself damaged the repository, and `verify` fails; put the directory back from where
it went, or restore it from a backup. See [Directories Held While a Lock Is
Held](../reference/concurrency-locking.md#directories-held-while-a-lock-is-held).

### `error: repository has interrupted or divergent ref publication state`

`verify` found a ref whose pointer and log disagree. A command stopped between writing the ref's pointer and its log record (`branch
create`, `tag create`, `sync adopt-tag`, `merge`, `seal`, `sync seal`, an import). The line under it names the code and the way out:
- ``ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG]: authoritative pointer leads committed ref log by one transition; run `prikk ref
  complete <ref>` ``: the publication can be finished. `prikk ref complete <ref> --plan-only` shows the record it would append and the
  key that would sign it; any adopted maintainer key may finish it. Run it without `--plan-only`, and `verify` exits `0`. Running the
  stopped command again does not finish it: `branch create` refuses with ``branch <ref> has an interrupted publication; run `prikk ref
  complete <ref>` to finish it``.
- Where a `seal` stopped there and its queue still holds exactly the block's patches, the line names `prikk seal --allow-no-audit` first:
  it finishes the publication and the queue. `prikk ref complete` would finish the publication alone and leave the `seal` due.
- `PRIKK-VERIFY-REF-POINTER-LEADS-LOG` with ``<n> incomplete trailing byte(s)``: the same, and `ref complete` removes the tail too.
- `PRIKK-VERIFY-REF-DIVERGENCE` (`ref-log chain or sequence diverges for <ref>`, or one of two `format-2` shapes): the pointer cannot be
  finished (an untrusted signer, a broken chain, a missing target, or damage in the ref log). No command repairs it in place: keep the
  repository as it is and restore a sound copy.

Where the pointer index is what is damaged, `prikk doctor --rebuild-pointer-index --plan-only` derives it again from the ref log; it
refuses while any ref has a lead `ref complete` can finish, and names it.

### `error: precondition not met: repository mutation is blocked by an interrupted publication for <ref>: its pointer leads the ref log by one sound transition; …`

The same interrupted publication, from a command that would write (`commit`, `seal`, `branch create`, `merge --into`, `trust maintainer
add` and the rest). Nothing was written. The message ends with the command that clears it, as `verify`'s line does: `prikk ref complete
<ref>` (which signs: it needs a maintainer key adopted here), or, where the queued patches are already sealed in the block the pointer names, `prikk seal --allow-no-audit`.
**A repository with no maintainer key** is told the other way, in the same sentence: run the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again, which finishes the publication from the bundle's record
([Following One Branch From a Shared Place](shared-branch.md#an-import-that-was-stopped)). Then run the command again.

### `error: precondition not met: repository mutation is blocked by incomplete ref publication: <state>; …`

A command that would write found the ref stores in a state it will not write over. Nothing was written. Each state names its own way
out:

| The sentence says | The way out |
|---|---|
| `a seal stopped after it published, before it cleaned the queue (…)` | `prikk seal --allow-no-audit` ([below](#prikk-verify-ref-active-cleanup-pending)) |
| `the ref pointer index has a damaged record` | `prikk doctor --rebuild-pointer-index --plan-only`, then without `--plan-only` |
| `the ref log is ahead of the pointer index for <ref>` | the same rebuild. It refuses a pointer the log does not hold, or one more than one transition ahead, and says so |
| `a ref-log record carries a time this version never writes (…)` | the record is legacy data; `prikk verify` reports it as `PRIKK-VERIFY-REF-LEGACY-TIMESTAMP` and names the way out |
| ``run `prikk verify`, which names the way out of this state`` | a state the sentence cannot name; `prikk verify` and `prikk doctor` print the way out |
| `<ref> names RefState <id>, which this repository does not hold; …` | restore a sound copy (the entry that follows this table, which a command that only reads prints as `error: integrity error: …`) |
| `<ref> names RefState <id>, which the object index does not list although a container holds it: …` | `prikk doctor --repair-index` (the entry after that one, printed the same two ways) |

### `error: integrity error: <ref> names RefState <id>, which this repository does not hold; no command repairs a missing RefState in place: restore a sound copy …`

The object a ref points at is in no container. Every command that reads the ref prints this. `prikk doctor --repair-index` and
`--rebuild-pointer-index` do not restore it. Restore a sound copy: `prikk setup <new-dir>`, then, there, `prikk archive verify <backup>` and
`prikk archive import <backup> --adopt` ([Backup and Restore](backup-restore.md#restore)).

### ``error: integrity error: <ref> names RefState <id>, which the object index does not list although a container holds it: run `prikk doctor --repair-index` …``

Since 0.71.0. **Nothing is lost.** The object is in a container, and the object index (`containers/index.container`), which is only a list of where
the records are, does not name it: the file is gone, or it was cut at an entry. Every command that reads the ref prints this, and so do `verify` and `doctor`
(`ref-state-index-lost`, with `prikk doctor --repair-index` as its typed repair). Run it: it rebuilds the index from the containers and touches no container. Then
`commit`, `seal` and `verify` work as before, and commits that were waiting for a `seal` are still queued. The same sentence ends with this advice wherever a Block, a
Blob or a lifecycle replay says an object is missing and a container holds it. Before 0.71.0 the sentence said *no command repairs a missing RefState*, and the repair
cured it.

### `error: integrity error: the ref log has a damaged record at byte offset <n>: <detail>; this is not an incomplete publication and no seal retry resolves it -- …`

A complete record in the ref log fails its checksum: damage, not an interrupted write. Every command that publishes refuses, and so do
`ref complete` and the pointer-index rebuild (`… this is not a tail and no repair resolves it …`). `--repair-tails` refuses interior damage.
Keep the repository as it is and restore a sound copy.

### `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`

`verify` and `doctor` print ``ref-publication [PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING]: pointer and log agree but matching active
publication state remains`` and ``way out [a seal stopped after it published, before it cleaned the queue]: run `prikk seal --allow-no-audit`
for the affected ref, with the maintainer key that seals here``. A `seal` was stopped after it published its block and before it emptied the queue, which still
holds exactly the patches that block sealed. Nothing is lost and nothing is damaged. `prikk status` shows them as queued, and `prikk
status --format json` names the block in `queue.already_sealed`. `commit` and `uncommit` refuse, naming the block. Run `prikk seal
--allow-no-audit`: it finishes the cleanup and publishes nothing new.

### ``note: active WAL ref metadata exists but the active WAL is empty; the next `prikk commit` replaces it``

`verify` prints this note, and `doctor` reports `info [PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS]` (`…-MALFORMED-DEBRIS` where the file is
damaged): `.prikk/active/default/ref-name` names a branch while the queue is empty. Nothing needs to be done: the next `commit` replaces the
file.

### `ref-publication [PRIKK-VERIFY-REF-CANDIDATE-DEBRIS]: non-authoritative ref pointer candidate remains`

A file in `.prikk/refs/tmp`, which no command writes or reads. It refuses no writer, and `verify` exits `0`. Its way out is `prikk
doctor --remove-ref-candidates --plan-only`, then the same command without `--plan-only`: it saves each file to the recovery log first. A
directory or a symbolic link there instead makes `verify` fail its `refs` stage (`unexpected non-file in ref candidate directory`). For an
empty directory the same two commands apply; for anything else prikk never wrote it, so look at what it holds, then remove it yourself.

### `error: lock conflict: an archive import did not finish (id <id>); every repository writer refuses while its journal is present -- …`

An `archive import` was stopped (killed, or the machine was lost) after it wrote its journal, `.prikk/import/journal`, and before its commit point. Every writer and every import refuses
while the journal is present; `verify` is not affected, and `doctor` names it as `PRIKK-DOCTOR-INTERRUPTED-IMPORT`. Where the stopped import also left lock files, run `prikk unlock` for them first, once no holder is running. Then:

- **Run the same import again.** It resumes. Where a file it wrote into the worktree has been changed, it refuses, names the file and says what to do (the sentence below).
- **Or `prikk doctor --cancel-import <id>`** (`--plan-only` says what it would do first): it saves the bytes it cuts to the recovery log, cuts the import back, removes the files the import wrote that are unchanged
  since, keeps and names the ones you changed, and empties the journal. **It removes files, not the directories** the import may have created for them. Where it leaves any, its last line names them (*left 2 empty directories the import may have created (it removes files, not directories): a, a/b*; `--plan-only` says *would leave*): remove them with `rmdir` if you do not want them.

**While a file the import wrote is changed**, the resumed import (and `branch switch`) refuses with *the worktree is not clean against \<ref\>: \<path\> (modified); an archive import did not finish (id \<id\>); nothing was
written …*. It names each way once: put each changed file back as the import wrote it and run the same import again; `doctor --cancel-import <id>`; or move the changed files aside and run the same import again, which cuts the import back (that run exits `1`
and keeps nothing of it), and then once more, which imports. [Backup and Restore](backup-restore.md) walks each.

### `error: lock conflict: the archive import journal (.prikk/import/journal, id <id>) does not read: it is <why> …`

The journal is not empty and is too short, has a checksum that does not match, or is not a journal: a full disk or a damaged file cut it. Every writer and every import refuses with this sentence, which names `prikk doctor --cancel-import <id>`. The id is
the first 16 hex characters of the SHA-256 of the journal's bytes. Run it (`--plan-only` says what it would do first): it saves the journal's bytes to the recovery log, empties the journal and **removes nothing else**, because nothing can say what the import wrote. Then run `prikk verify` and `prikk doctor`, which name what is left (a ref whose pointer leads its log is named with `prikk ref complete <ref>`, which needs a maintainer key adopted here), and run the same import again. A journal of a newer version is not this: finish or cancel it with that prikk, or upgrade.

## Something not listed here

Run [`prikk doctor`](tutorial.md#doctor). It diagnoses, and its recommendation lines usually name the next step. If they do not, the
message is real, and this page does not list it.

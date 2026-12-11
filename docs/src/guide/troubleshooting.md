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

## Setup and keys

`prikk key status` reports each key's state below without a commit or a seal to provoke it, and exits `0`: the file in effect, whether
it is usable, and why not. See [Can I Sign Here?](security-setup.md#can-i-sign-here), and [First Run](first-run.md) for where the
key directory is.

### `error: author signing is required: no seed at <path>. Create one with …`

There is no AUTHOR seed where prikk looked, and every commit is signed. The message names the file and three ways out: create it
with `prikk key generate --out <path>`, run `prikk setup` in a new project directory, or set `PRIKK_AUTHOR_SEED_FILE` to a seed file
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

The seed file is shorter than a seed, or lacks its newline. prikk cannot tell a file a killed `setup` or `key generate` left from a seed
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

The file is longer than a seed. A file of the right length with a character that is not hex reads `<path> contains a non-hex character;
this is not a seed …`. Neither is what a killed run leaves, so the way out is the backup: if the file was damaged,
restore it from your backup (the key id is in the `.key-id` file beside it). `prikk key status` reports both as `reason: undecodable`.

### `error: author signing refused: <key-id file> holds key id <id>, but the seed at <path> derives <other> -- the file does not belong to this seed. …`

The key-id file beside the seed names another key: the seed was replaced, or the file was copied or edited. Restore the seed the file
belongs to, or remove the file, and the id is derived from the seed again. To sign under an id of your choosing, set `PRIKK_AUTHOR_KEY_ID`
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

A repository of format 8 or below. Its trust policy file was cut short, or its first adoption was interrupted. **The way out is three
steps, in this order:**
1. `prikk doctor --repair-tails`, which removes the partial bytes (`trust policy: truncated <n> trailing byte(s)`);
2. `prikk trust maintainer add` with the key's id and its **original** public key;
3. the command again.

The message names steps 1 and 2 the other way round. `trust maintainer add` refuses while the partial bytes are there (`the trust policy
container has an incomplete tail at byte offset 0 …`), so remove them first.

### ``error: precondition not met: <path> already holds a repository; to use your existing maintainer key here run `prikk trust maintainer add --key-id <id> --public-key <hex>`, or pick a different directory for a new project``

`prikk setup` makes a repository and keys, and this directory already holds a repository with history, a queue or an adopted key. Nothing
was done. To work in this repository with the keys you have, run the `prikk trust maintainer add` the message spells out from your key
directory. To start a new project, point `setup` at another directory. A directory that holds only what `init` makes is not refused:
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

### ``error: integrity error: the format marker is lost (.prikk/FORMAT is absent): `prikk format upgrade` verifies the repository and writes format 9, or 10 where the chain's anchor (…) is there; or restore a sound copy …``

The repository holds more than `init` makes, so the format number it had cannot be read back, and `init` refuses to guess it. Run
**`prikk format upgrade`**. It runs `prikk verify`'s check and, only if that passes, writes the marker: format 10 where the trust chain's
anchor (`.prikk/anchor/trust.container`) is there, format 9 where it is not, and says which. It changes no history and no keys.
- **At format 9, read its `limit:` line.** A format-10 repository that lost its anchor as well as its marker also reads as format 9, and
  the anchor no longer protects it. A second `prikk format upgrade` moves it to format 10 and makes a new anchor from the chain as it is
  then, so check the adopted keys first (`prikk trust maintainer list`).
- **If it refuses**, nothing is written, and `prikk verify` cannot say why (it needs the marker too): restore a sound copy, as the message
  says ([integrity and recovery](../reference/integrity-recovery.md)). If a killed `format upgrade` left its lock, `prikk unlock` lists it.

### `error: integrity error: the repository format marker .prikk/FORMAT holds "<bytes>", which is not a well-formed format marker (one of 6, 7, 8, 9 or 10 followed by a newline): …`

`.prikk/FORMAT` is there and damaged: a number without its newline (`10`), more than one newline, a carriage return, or text that is not a
number. The message quotes what it holds, escaped (at most 64 bytes). A damaged marker is a lost one whose number is not known, and the
way out is the same: **`prikk format upgrade`**, as [above](#error-integrity-error-the-format-marker-is-lost-prikkformat-is-absent-prikk-format-upgrade-verifies-the-repository-and-writes-format-9-or-10-where-the-chains-anchor--is-there-or-restore-a-sound-copy-),
or a sound copy. With `--format json` the refusal is `damaged-repository`.

### `error: integrity error: the repository format marker .prikk/FORMAT holds "<n>\n", and <files> hold what no format below 9 writes, so the marker is damaged: …`

The marker says 6, 7 or 8, and the repository holds a trust chain, its witness or its anchor, which only format 9 and 10 write. The
marker is the damaged part: it was edited, or restored from an older copy. Do not edit it again. **Run `prikk format upgrade`**, as
[above](#error-integrity-error-the-format-marker-is-lost-prikkformat-is-absent-prikk-format-upgrade-verifies-the-repository-and-writes-format-9-or-10-where-the-chains-anchor--is-there-or-restore-a-sound-copy-);
if it refuses, restore a sound copy. With `--format json` the refusal is `damaged-repository`.

### `error: unsupported format version: <n>`

The marker names a format this prikk does not read, such as `11`: the repository may have been made by a newer prikk. prikk never
touches it, `format upgrade` included. Use the prikk that made it ([release compatibility](../reference/release-compatibility.md)).

### `error: i/o error: repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities`

You ran a command that writes (`init`, `commit`, `seal`, …) on a platform other than Linux, macOS or Windows. Commands that only read
(`verify`, `log`, `status`, `doctor`) work wherever prikk builds; writing does not ([Platform Support](../reference/platform-support.md)).

## The worktree

`prikk worktree-status` lists what `commit` would record and what it would refuse, without committing ([Worktree Status](worktree-status.md)).
Two states print no message of their own: files that came back or were lost after a power loss on Windows
([platform support, residual (a)](../reference/platform-support.md#the-durabilitycontract-methods-on-windows)), and a repository on FAT or exFAT, where no
executable bit is kept ([platform support](../reference/platform-support.md#what-is-not-covered-here)).

### `error: precondition not met: worktree has no node-addressed changes to commit`

Nothing changed since the last commit or seal: no new, edited or deleted file. Change something first. If you did edit a file and
`verify` or `doctor` reports [`PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`](#prikk-doctor-commit-index-divergence), the edit is hidden by the
commit-index; follow that section.

### `error: precondition not met: <path>: worktree symlink authoring is out of scope`

`commit` found a symbolic link where it records a regular file: an untracked link, or a tracked file replaced by one, a dangling link
included. prikk does not record symbolic links. Replace the link with a regular file, move it out of the repository, or add it to
`.prikkignore` ([Ignoring Worktree Paths](ignore.md)), then commit again. `prikk worktree-status` lists the same paths under
`refused paths:`.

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
valid UTF-8: <name>`. `commit` refuses the whole commit rather than skip the file; `prikk worktree-status` lists it under `unsupported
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

The worktree holds the current branch's files, and its record still names the branch it was switched from. A switch by prikk 0.63.0 or
earlier that stopped part-way leaves this ([what older releases left](../reference/release-compatibility.md#what-older-releases-left)).
Run `prikk branch switch heads/<name>`, the command `doctor` and the refusals name. Do not commit onto the branch you left: the commit
would record `heads/<name>`'s files as your changes. If such a commit is already queued, do not seal it: `prikk uncommit <patch-id>` takes
it out and changes no file (it takes the newest queued commit, so take later ones back first). Then run the switch.

### `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`

The commit-index (`.prikk/cache/commit-index.v2`) lets `commit` skip reading a file whose size, times and identity match what it
recorded. It is a cache and holds no history: nothing recorded in the repository is wrong. `verify` and `doctor` report a disagreeing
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
See [snapshot materialization](checkout/snapshot-materialization.md).

### ``error: precondition not met: <old> -> <new>: the source is present in the worktree again, so the declared move is not what the worktree holds. Run `prikk mv <new> <old>` to drop the declaration, or `prikk mv <old> <new>` to make the move again``

A `prikk mv` declared that `<old>` became `<new>`, and the worktree says otherwise: most often the move was undone with a shell `mv`. Nothing is
missing or modified, so `worktree-status` reports it under `refused declarations:`. Run one of the two commands the message names:
`prikk mv <new> <old>` drops the declaration (it nets to no move), and `prikk mv <old> <new>` makes the move again. A shell `mv` back is not
a way out: it makes the state again. If both paths exist, `prikk mv` refuses either way until one copy is set aside.
See [Declared Moves](patches/declared-move.md).

### `error: precondition not met: the worktree is not clean against <ref>: <path> (modified); commit it, or restore those files, before switching (…)`

`branch switch` replaces the tracked files with the other branch's, so it refuses while any of them differs from the branch you are on.
Each path is listed with what differs: `modified`, `missing`, `unsupported-path`, or `mode` (only the executable bit; `modified, mode` is
both). Commit the changes, or restore the files (a `chmod` back for `mode`), and switch again. Untracked files do not count and are never
touched. `merge --into`, `branch create --from`, `sync seal` and `archive import --adopt` onto the current branch refuse in the same words,
ending `before merging <from> into <into>`, `before creating <ref>`, `before sealing onto <ref>` or `before adopting <ref>`.

Where the message says ``its record says nothing was written here, so `commit` cannot record these yet``, the worktree's record is one an
older `init` wrote over history ([what older releases left](../reference/release-compatibility.md#what-older-releases-left)), and `commit`
refuses over it too. To keep your changes: take back a declared rename (`prikk mv <new> <old>`), move the changed files aside, run
`prikk branch switch <the current branch>` (it writes the record and brings back a deleted file), redo your changes and commit. To give them
up: restore the listed files (`prikk cat --path <path> --ref <the current branch> --output <path> --force`) and switch.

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

`merge --into`, `branch create --from`, `sync seal` or `archive import --adopt` was about to write the current branch's new files, and an
untracked file sits at one of those paths. Nothing was written. Move the listed paths aside and run the same command again.

If the file appeared after the branch moved (another program wrote it in between), the message reads `<ref> was published, but <n> file(s)
are in the way of materializing it into the worktree: …; move them aside, then run prikk branch switch <ref> to finish`. The branch is
published; the switch writes the files.

### ``error: precondition not met: refusing to commit: <ref> is now at Block <block>, and this worktree was last written from Block <block>; …; run `prikk branch switch <ref>` …``

The branch moved and the worktree was not written from it: an `archive import`, a `sync seal` or a `merge` moved it, or you commit with
`--ref` onto a branch other than the one the worktree was written from. Committing now would record the files you did not receive as deleted,
or undo what moved the branch. The message lists the paths and ends with the command that brings the worktree up to date: run it, then commit
again. `prikk worktree-status` reports the state as `behind <ref>`.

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
`PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`. Move aside any file the stopped run named, and run that command.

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
- **The current branch has no published history yet** (a first `bundle import --adopt`, `archive import --adopt` after `doctor
  --cancel-import`, or a first `sync seal` or `branch create … --from` onto it, stopped). `commit`, `status` and `doctor` name `prikk branch
  switch <current branch>`. Where nothing was published, the switch says so, clears the marker and writes no file: run the stopped command
  again.
- A file `<name>.tmp.<number>.<32 hex digits>` beside a file the run was writing is prikk's own: see the next section.

### `error: precondition not met: refusing to commit: <path> is a temporary file … while writing <name>; delete it, or rename it if it is yours (nothing was written)`

prikk writes a worktree file through a temporary beside it, named `<name>.tmp.<number>.<32 hex digits>`, and a kill inside that write leaves
it. `commit` records nothing while a new file of that shape is there.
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
branch never gets this message, published or not; `prikk status` names it.

If the message goes on `; remotes/<ref> exists: received refs are read by …`, the name belongs to a received ref. Pass it as
`remotes/<ref>` to a command the message names, or take it into a local branch with `prikk merge --from remotes/<ref>`.

### `error: precondition not met: remotes/<ref> is a received ref, and this command does not accept received refs; …`

Received refs (`remotes/…`, from `prikk bundle import` or `prikk sync accept`) are pointers this repository has not adopted. `log`,
`merge-evidence`, `merge-plan` and `bundle preview` read them; `checkout`, `inverse-plan`, `rollback-preview`, `bundle export`, `branch
create --from` and `tag create --target` do not. To work on that history, merge it into a local branch with `prikk merge --from remotes/<ref>`.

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
`merge --into`, `branch create --from` and `archive import --adopt` say the same where they would move a branch that holds unsealed work.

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

### ``the imported history did not replay cleanly at block <id>; run `prikk verify` ``

An adopting import (`archive import --adopt`, `bundle import --adopt`) printed this on stderr after its report, and exited `0`. The branch is published and the objects are stored; the import then walked the adopted history once, recomputing each Block's state root, and found a Block whose root is not the one it signs (or that it could not read). The Blocks before it are recorded as confirmed, the named Block and everything after it are not. `--format json` on stdout is unchanged; nothing is printed for a history that replays cleanly.

**The way out is `prikk verify`**: it names the Block and what is wrong with it. Until the history is sound, a `commit` that edits a text file in it refuses the same way (next entry). Re-import from the source if it has a good copy, or restore from a backup ([Backup and Restore](backup-restore.md)).

### ``error: integrity error: the history does not replay cleanly at block <id> (<reason>); run `prikk verify` ``

A `commit` that edits a text file whose baseline text no stored blob holds needs the history behind it, and walked it to anchor the edit. A Block on that walk does not replay to the state root it signs, so the commit refused and recorded nothing: authoring on top of it would build on history `seal` and `verify` refuse too. (Through 0.57.0 the commit was authored.)

**The way out is `prikk verify`**, which names the same Block and the cause. A repository that received this history (`archive import --adopt`, `bundle import --adopt`) was told so by the import's own stderr line (previous entry); re-import from a good copy or restore from a backup ([Backup and Restore](backup-restore.md)). A commit that edits no existing text file is not affected.

### `error: integrity error: index entry for <id> resolves to an envelope with computed id <other>`

The object index points at the wrong record: the entry claims an object lives at a location that
actually holds a different one. Your objects are intact — the containers are self-describing and
carry every byte needed — it is only the index that is wrong. Run

```sh
prikk doctor --repair-index
```

which rebuilds the index by scanning the containers, touches no container bytes, and reports how many
entries it moved. Then `prikk verify` again.

This happened when two commands that both write objects ran at the same moment — for example a
`prikk commit` and a `prikk tag create`. Since prikk 0.40 that is prevented: the second command is
refused with `lock conflict` instead, so a repository cannot reach this state any more. The repair
exists for repositories damaged before that.

### The way out of a failing finding (0.57.0)

`prikk verify` prints, under what it fails on, a line `way out [<finding>]: …`, and `prikk doctor` carries the
same sentence as the recommendation of the same finding — both read it from one function, so they cannot
disagree. A sentence is always one of three things:

1. **A command that clears the finding** — typed against the damage, after which `verify` exits `0`:
   - an acknowledged commit that is damaged or gone, or a queue tail nothing can explain: `prikk doctor
     --discard-damaged-commits --plan-only`, then without `--plan-only` (it saves what it removes to the recovery
     log);
   - queue metadata that is missing, malformed, or names an owner the acknowledgment history does not recognize:
     `prikk doctor --restore-queue-target --ref <the branch the queued commits belong to>`;
   - a damaged ref pointer index: `prikk doctor --rebuild-pointer-index` (the ref log decides). **One damage can
     fail several things at once:** a damaged block container also fails the ref files whose records name that
     block, so `verify` prints two lines. The rebuild is the way out of the *ref file* only when the pointer
     index is what is wrong; when it says `nothing written` and the finding stays, the ref names an object
     that is damaged or missing, and the stored-object line is the one that applies;
   - a derived cache that disagrees with its source: `prikk doctor --rebuild-caches`;
   - a received ref that failed: `prikk received remove <ref>`.
2. **The sound-copy sequence**, for damage no command repairs in place (a damaged stored object or block, a
   damaged ref log or other appended file, a false merge baseline, a substituted or out-of-order queue record).
   Make it from a backup taken while the repository was sound (`prikk archive export <backup>`):

   ```text
   prikk setup <new-dir>
   cd <new-dir>
   prikk archive verify <backup>
   prikk archive import <backup> --adopt
   prikk verify
   ```

   `setup` makes `<new-dir>` a repository and adopts this installation's maintainer key; the key that sealed
   the history must be adopted there too, which `archive verify` reports. `archive import --adopt` makes the
   backup's branch a local branch and writes its files (`prikk bundle import --input <bundle> --adopt` does the same for
   one branch; without `--adopt` the bundle's branch is a received ref only). **Only sealed history travels in a backup:** a commit still waiting for a
   `prikk seal` is made again in `<new-dir>`.
3. **The honest sentence** that no command repairs it in place, followed by (2) — and where a command that
   looks relevant is known to refuse, the sentence says so (`--rebuild-pointer-index` over a damaged ref log,
   `--discard-damaged-commits` over an earlier damaged record or an out-of-order queue, `--repair-tails` over
   interior damage).

### `doctor` reports a finding `verify` fails on (0.57.0)

`prikk verify` exits non-zero on eleven conditions, and `prikk doctor` reports every one of them. The
five it used to pass over, with what to do:

- `warning [PRIKK-DOCTOR-RECEIVED-REF-DAMAGED]` — a `remotes/…` pointer failed verification. It is what
  another repository sent, not local history: `prikk received remove <ref> --plan-only`, then
  `prikk received remove <ref>`; receive it again if you still want it.
- `warning [PRIKK-DOCTOR-LIFECYCLE-CACHE-DIVERGENCE]` — a derived cache disagrees with a replay. Nothing
  recorded is wrong, and `doctor` keeps exit `0`, but `commit` trusts this cache for an incremental step and
  replaces it with a full replay only every 64 steps, so **run `prikk doctor --rebuild-caches` before your
  next commit** (`--plan-only` first): it replays the current branch's lineage from scratch and writes the
  cache, under the lock `commit` takes, and `verify` is clean afterwards.
- `error [PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE]` — a merge block's signed baseline claim is false. No
  command rewrites signed history; restore a sound copy (the full sequence is under
  [The way out of a failing finding](#the-way-out-of-a-failing-finding-0570)).
- `error [PRIKK-DOCTOR-ACTIVE-WAL-ORDERING]` and
  `error [PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-EARLIER-RECORD]` — the active WAL's records are out of
  order, or an earlier record was substituted. Each is scoped to the `default` session, so it refuses
  that session's repair and no other's. Sealed history is not affected; the queued commits are, and only
  sealed history travels in a backup. **With nothing published** a substituted record's finding says so
  instead (0.64.0): keep the directory, run `prikk setup <new-dir>`, copy your files there and commit them
  again.

### `error: integrity error: active WAL has a damaged record (damaged record at byte offset N; K sound record(s) follow it); …`

A record in the queue of unsealed commits is damaged, and **K intact records stand behind it**. `prikk verify` and `prikk doctor` name
it and exit non-zero. `prikk doctor --repair-wal-tail` will **refuse** and leave the file exactly as it is: that switch truncates only a
*torn tail*, the incomplete last record left by an interrupted commit, and this is not one (a sound record follows the damage). Keep the
repository as it is and copy `.prikk/active/` aside before doing anything else: the intact records can still be read. A torn tail, by
contrast, shows as `trailing partial WAL bytes: N` and a `PRIKK-DOCTOR-WAL-TRAILING-PARTIAL` warning, and `--repair-wal-tail` is the
right answer to it. (Before 0.48.0 a damaged length was mistaken for a torn tail and the repair deleted the intact records after it.)

### `error: ... the bytes after byte offset N look like many frame headers; …`

**0.49.0 (RFC 167).** A torn or invalid frame's own resynchronisation scan — checking whether a sound
frame is hidden somewhere later in the file, before concluding this is an ordinary crash tail — gave up
after reading 8 times the file's own size without finishing (the message's own words: this binary
"stopped checking ... and treats this as damage, not a torn tail"). This is not a torn tail: the scan
could not rule one out, and ambiguity always resolves to damage, never silently to a tail. In practice
this needs a file deliberately packed with fake frame headers; an honest crash does not produce it
(random bytes following an accidental magic match almost never also claim a plausible length).

A scan this long is damage, not a torn tail, and the tail repairs refuse damage. For a WAL, `prikk doctor` reports
a failed record (`PRIKK-DOCTOR-VERIFY-WAL-RECORD-INCOMPLETE`) and, since 0.57.0, says what is true: `prikk doctor
--discard-damaged-commits --plan-only` shows whether the damaged record is an acknowledged commit it can remove or
declare lost, and when it refuses no command repairs the queue in place, so restore a sound copy (see
[The way out of a failing finding](#the-way-out-of-a-failing-finding-0570)). For the other files, the diagnosis is again `prikk doctor`:

- the pointer index: diagnose with `prikk doctor`; `--repair-pointer-index-tail` refuses damage;
- trust policy or the received index: diagnose with `prikk doctor`; `--repair-tails` refuses damage;
- an object container or the ref log container: **no automated repair.** If `doctor` also reports it as an
  unreferenced remnant, nothing needs the frame and no action is required; otherwise the way out is a copy
  of a sound repository, the same as any other damaged record in these two files.

### `error: N queued commit(s) have lost the record of which branch they belong to`

**Affects 0.20.0 through 0.48.0** (the stranding itself); **0.49.0 adds the way out.** A crash during a
commit *after the first one in a session* could leave `.prikk/active/default/ref-name` empty while the
queue of unsealed commits (the active WAL) still held one or more records — because every commit, not
only the first, used to rewrite this file by a durable truncate then a durable append, and a crash
landing between the two left it empty. 0.49.0 also closes the same condition reached a second way: the
file present but naming a *different* ref than the session's own commit witness does (RFC 166 D6) — both
read identically, since a session cannot have two owners. Either way, the commit itself is not lost (its
bytes are durably queued), but nothing can tell which ref it belongs to, so the way through is blocked:

- `prikk status` shows `queued patches: N targeting <missing metadata>`, with a warning naming the exact
  text below;
- `prikk verify` and `prikk doctor` both exit `1`;
- `prikk commit`, `prikk seal` and `prikk rollback-draft` all refuse with the same text, naming a
  concrete command to run. When this session's own commit record (its "witness") is still readable, it
  names the branch *that* record remembers:

  ```
  error: 2 queued commits have lost the record of which branch they belong to. This session's own
  commit record names heads/main. Check with: `prikk doctor --restore-queue-target --ref heads/main
  --plan-only`
  ```

  Without one (the record itself is gone, or this is a session a pre-0.49.0 binary left behind), it
  names your current branch instead, as a plain assumption:

  ```
  error: 1 queued commit has lost the record of which branch it belongs to. Your current branch is
  heads/main. Check with: `prikk doctor --restore-queue-target --ref heads/main --plan-only`
  ```

  (`commit`'s own text is prefixed `integrity error:`; the others are not, otherwise identical.)
- `prikk doctor --repair-wal-tail` and `prikk doctor --repair-tails` do not help: there is no torn tail
  here for either of them to repair.

**The ref always comes from you** — `--restore-queue-target` never reads it from the witness, even when
the refusal shows one as a hint. **With a readable commit record, `--ref` must match it** — a mismatch
refuses, rather than silently preferring one source over the other. **Without one, `--ref` must be your
current branch** (`prikk status`'s own `current branch: <ref>` line, which reads a different, unaffected
file and so stays right even while `ref-name` itself is empty or disagrees) **unless you pass
`--not-current-branch`** — for example, if you made these commits with `commit --ref <other>` while
sitting on a different branch. A current branch that is closed (`status` shows *current branch: heads/main
(closed)*; the refusal says *your current branch heads/main is closed*), or cannot be resolved at all, needs the same flag,
fail closed, since there is then nothing to compare `--ref` against.

**The way out**, run end to end against a real killed repository:

```sh
# If a previous run was interrupted mid-write, its lock may still be on disk. `prikk unlock` lists it
# with the recorded process id; clear it only once you have confirmed that process is gone. `--yes` clears it only
# when its holder "does not appear to be running"; an unknown or running holder needs `--force`:
prikk unlock --lock .prikk/active/default/active.lock --yes

# See what this would do first, without writing anything -- the plan shows each queued commit's own
# message and the paths it touches, and the target branch's latest sealed commit, never a bare hash:
prikk doctor --restore-queue-target --ref heads/main --plan-only

# Then do it:
prikk doctor --restore-queue-target --ref heads/main

prikk verify   # now exits 0
prikk seal --allow-no-audit   # the queued commit(s) seal normally, as the restore's own output says
```

```
$ prikk doctor --restore-queue-target --ref heads/main --plan-only
doctor repository: /path/to/.prikk
restoring 2 queued commits to heads/main:
  1. add a (a.txt)
  2. add b (b.txt)
heads/main has never been published -- these would be its first commits
plan only -- nothing written

$ prikk doctor --restore-queue-target --ref heads/main
doctor repository: /path/to/.prikk
restoring 2 queued commits to heads/main:
  1. add a (a.txt)
  2. add b (b.txt)
heads/main has never been published -- these would be its first commits
the 2 queued commits now belong to heads/main; publish them with `prikk seal --allow-no-audit`
```

When there is no commit record to defer to, the plan says so once, honestly, rather than guessing
silently: "prikk cannot tell which branch these commits were made on; your current branch is assumed.
If you made them with `--ref`, restore to that branch."

**Restoring to a branch other than your current one** needs `--not-current-branch`, and the refusal
without it names both branches:

```
$ prikk doctor --restore-queue-target --ref heads/other
error: your current branch is heads/main, but you asked to restore to heads/other; if these commits
were made with `commit --ref heads/other` (or `rollback-draft` on it), pass --not-current-branch to
confirm that; otherwise restore to heads/main instead
```

Nothing about the queued commits' own content is at risk at any point in this sequence — only the small
metadata file naming which ref owns it, rewritten in place (truncated, then appended). 0.49.0 also writes this file once
per session instead of once per commit, closing the window for every commit going forward; see [current
limitations](../reference/current-state.md) for the status of that fix.

**A restored owner is final for this verb**: once ownership is present, a second restore refuses the
same way a healthy session does, even to a different ref and even with `--not-current-branch` — a wrong
restore is undone by `prikk doctor --recovery-restore <run id>`, the run its output names, not by a second call.

### `error: a queued commit you were told had succeeded disagrees with the WAL in a way the WAL's own sound prefix cannot explain (RFC 166)`

**Affects every prikk before 0.49.0, which could not report this at all.** A single flipped byte in the
body of a queued commit's own last frame reads, by itself, exactly like an interrupted write: the
checksum it carries no longer matches, and nothing past it decodes either, so the reader cannot tell "a
process was killed mid-write" from "this byte changed after the commit already finished." Before 0.49.0
that ambiguity resolved in favor of the crash reading — `doctor --repair-wal-tail` treated it as a torn
tail and deleted it, silently, even though the commit had already succeeded.

0.49.0 keeps a small acknowledgment record (one per active session, `.prikk/active/<name>/witness`) and
checks it against the queue before answering. When the queue it names no longer matches, it says so
instead of guessing:

```
$ prikk verify
...
trailing partial WAL bytes: 713
...
acknowledged commits: sequence 1 is damaged
...
error: a queued commit you were told had succeeded disagrees with the WAL in a way the WAL's own sound
prefix cannot explain (RFC 166)
```

(exit `1`; before 0.49.0 this exited `0`, with `trailing partial WAL bytes: 713` the only hint, read
as a harmless tail.)

```
$ prikk doctor
...
error [PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE]: a queued commit you were told had succeeded
(sequence 1) is damaged
  recommendation: run `prikk doctor --discard-damaged-commits` to remove it; it was already
  acknowledged, so it cannot be removed as a crash leftover
...
error: doctor found repository health errors
```

```
$ prikk doctor --repair-wal-tail
...
active session "default": skipped -- this active session has its own blocking issue: a queued commit
you were told had succeeded (sequence 1) is damaged
...
error: doctor repair skipped one or more active sessions; see the per-active outcomes above for which
and why
```

**The way out**, run end to end against a real killed repository:

```sh
# See what this would remove first, without writing anything:
prikk doctor --discard-damaged-commits --plan-only

# Then do it -- the removed bytes are saved to the recovery log first, all-or-nothing:
prikk doctor --discard-damaged-commits
```

```
$ prikk doctor --discard-damaged-commits --plan-only
doctor repository: /path/to/.prikk
acknowledged commit at sequence 1 (patch 01157f0c...)
340 bytes saved to recovery/log (planned, nothing written) before truncation
plan only -- nothing written

$ prikk doctor --discard-damaged-commits
doctor repository: /path/to/.prikk
acknowledged commit at sequence 1 (patch 01157f0c...)
340 bytes saved to recovery/log (planned, nothing written) before truncation
damaged commit discarded
```

After it, `prikk verify` exits 0 again. The removed bytes are kept until `prikk doctor --recovery-clear` removes them.
They are saved under the run the output names. `prikk doctor --recovery-list` groups the saved entries by run, and
`prikk doctor --recovery-restore <run id>` undoes the whole discard when its conditions hold: the WAL and the commit
witness come back byte-for-byte, and the run's files are checked first, so a later repair that changed one of them is
named (`restore run <later id> first`). The content is read back by restoring the run (the queued commit's own
content, not just its presence, since the WAL body is the signed Patch envelope itself). Rows 5 (the record no longer present at all) and 7 (the acknowledgment history
itself unreadable) are the same verb's job too, with no sequence or Patch id to name in row 7's case —
the plan still says so, honestly, rather than guessing one.

**If the acknowledgment record itself is what's damaged, not the queue:** `doctor` reports a warning
(`PRIKK-DOCTOR-COMMIT-WITNESS-DAMAGED`) instead of an error, and does not refuse — nothing acknowledged
is at risk when the queue itself is sound. `doctor --repair-tails` rebuilds it from the sound queue.

### `error: integrity error: the ref pointer index has an incomplete tail at byte offset N (M byte(s) follow); …`

`seal`, `branch create`, `tag create` and `merge` each refuse **before appending to the pointer index
itself** — the file this refusal protects is always untouched by it. From 0.49.0 (RFC 164 Rule D) they
also refuse before writing any object of their own: `seal`, `tag create` and `merge` run this check at
the start of the command, before their patch, block or tag object is written, and `branch create` writes
no content object before its own pointer-index append. A refusal therefore leaves nothing new behind.
(A refused attempt made by a binary older than 0.49.0 may have left ordinary, content-addressed objects
that nothing references; `verify` still exits 0, and a retry after the repair below reuses them.)

**`prikk compact --pointer-index` refuses the identical way**, before touching anything (RFC 164 round
2, carried to 0.49.0 release prep): the live slot it is about to read and reduce ending in a torn tail
is the same unclean-tail refusal, the same advice, just reached from a different writer — `--plan-only`
is unaffected, since a plan-only run never writes behind the tail it would otherwise refuse over.

This file also has its own narrower `doctor` verb, which repairs only this file. The entries below use
`prikk doctor --repair-tails`, which covers this file too (`args.rs:101`):

```sh
prikk doctor --repair-pointer-index-tail
```

which truncates the incomplete trailing record under the pointer-index lock, saving the removed bytes to
`recovery/log`, the same way `--repair-wal-tail` does for the WAL. After it, `prikk verify` should exit
0, and the publication that refused can be retried.

### `error: integrity error: the trust key container has an incomplete tail at byte offset N (M byte(s) follow); …`

`trust maintainer add` refuses before writing anything, but **only when adding this key would actually
append to the file** — a new key id, or an existing one under a different (conflicting) public key. Both
have to write to `.prikk/trust/keys.container`, and its own last write was interrupted (a crash
mid-append); this command would otherwise append behind that torn tail, blind. **Re-adding a key id
already adopted with the same public key is unaffected**: it appends nothing, so it succeeds regardless
of the tail. Fixed in 0.49.0 (RFC 164 Rule A): the tail is defined by position here now, the same way it
already was for the WAL and the pointer index — a torn prefix, zeros, or garbage all count, whatever the
shape. Run:

```sh
prikk doctor --repair-tails
```

which truncates the incomplete trailing record under this file's own lock, saving the removed bytes to
`recovery/log` first. After it, `prikk verify` should exit 0, and `trust maintainer add` can be
retried.

### `error: integrity error: the trust policy container has an incomplete tail at byte offset N (M byte(s) follow); …`

The same refusal as the trust-key one above, for the trust-policy container instead
(`.prikk/trust/policy-a.container` or `-b.container`, whichever `prikk verify`'s own report names as
live) — `trust maintainer add` and `trust maintainer remove` both read this container, and both refuse
here **only when they are about to append their own new snapshot**: `add` of a key id not yet in the
policy, or `remove` of one that is (and is not the last one). Re-adding an already-adopted key, or
removing one that was never adopted, appends nothing and is unaffected by a tail here. The way out is
the same: `prikk doctor --repair-tails`, then retry.

### `error: integrity error: the author key container has an incomplete tail at byte offset N (M byte(s) follow); …`

A commit, a rollback draft, or a `bundle import`/`sync accept` refuses here **only for an author key id
this repository has not recorded material for yet** — recording it would append to
`.prikk/trust/author-keys.container`, and its own last write was interrupted (a crash mid-append); the
same shape as the two trust-store refusals above, for the file that records AUTHOR (not MAINTAINER) key
material. **A commit (or import) by an author key id this repository has already recorded material for
is unaffected**: it appends nothing to this file, so it succeeds regardless of the tail. **For a
`commit`, this check runs before any of the commit's own writes** (RFC 164 Rule D, 0.49.0): it sits
ahead of the blob, object-index and commit-index writes, so a refused commit by a new author key leaves
none of them behind. The check runs again immediately before the WAL append that would queue the commit.
(A refusal made by a binary older than 0.49.0 may have left an unreferenced blob and index entry; they
are ordinary content-addressed objects, and a retry after `prikk doctor --repair-tails` reuses them.)

### `error: integrity error: the received index has an incomplete tail at byte offset N (M byte(s) follow); …`

`bundle import` refuses **before writing anything at all** — not only leaving the received-ref index's
own live slot (`.prikk/refs/containers/received-index-a.container` or `-b.container`) untouched, but
also the bundle's own objects and any author-key material it carries: the check runs before the first
object write, the same as every other decision an import makes. (`sync accept` never writes to this
file; a received/`remotes/*` ref is only ever created by `bundle import`.) Run `prikk doctor
--repair-tails`, then retry the import.

### `error: integrity error: the <container>'s generation log has an incomplete tail at byte offset N (M byte(s) follow); …`

`prikk compact` refuses **before writing anything at all** — before the retired slot is truncated, not
only before the new generation record — when the container's own generation log (`<container>` is "ref
pointer index", "received index", or "trust policy container", whichever `compact` flag you ran) ends in
a torn tail from an interrupted `compact`. This is the same rule as the four container refusals above,
one layer up: `compact` already reads the generation log to pick the live slot, and this check rides that
same read rather than performing a new one. **`compact --plan-only` is unaffected**: a plan-only run
writes nothing, so it never refuses over a tail it would never write behind. Run `prikk doctor
--repair-tails`, then retry `compact`.

### `error: integrity error: <container> has a damaged entry; …` (seen for a damaged generation-log *record*, not a slot)

Seen from any command that reads a generation log's live slot — `status`, `log`, `branch list`, `seal`,
`commit`, `verify`, `doctor`, and `compact` itself for that container — for either of two reasons (RFC
164 Rule A, §9 and §9.2): a **sound** record follows damaged bytes further into the file, or the **last**
record is itself *complete* — its checksum verifies, recomputed with this format's own real magic and
version, over either the claimed length or the length to the end of the file — but its envelope still
fails, or its checksum itself is wrong. Neither is a tail: a tail is what a crash leaves, and a crash can
only leave something *incomplete* — a torn prefix, or zeros/garbage with nothing sound after them at the
very end. A complete record was fully written, **whatever its own stored magic, version, or length field
says** (one of those three can itself be the single corrupted byte, with the checksum and body untouched
— §9.2); a failing checksum or envelope on it is corruption after the fact, not a crash, so RFC 164 §9/
§9.2 treats it exactly like interior damage, never as a tail to be repaired away (repairing it away would
silently revert whichever slot it names to the previous one — measured, and closed, on a real build; a
corrupted header field did so even before any repair ran, until §9.2 closed that too).
**On the ref pointer index's own generation log, this stops every command that resolves a ref**, since
every one of them reads it; on the received-index and trust-policy generation logs, only `compact` is
affected. Trailing bytes that do not form a complete record (a torn tail) are truncated by `--repair-tails`,
as for every covered file; the removed bytes are saved to `recovery/log` first. Damage in the middle of the file,
or a complete but corrupt last record, has no repair: `--repair-tails` refuses it, rather than guessing which
bytes are safe to remove, or silently undoing the decision the damaged record carried. **This entry gives no truncation advice**: whether the
damage sits before a sound record or is the complete-but-corrupt last record itself, no offset here is
one a repair can safely remove.

**Handoff 165 Q1b:** `doctor` has nothing of its own for a damaged generation-log *record* (unlike a
damaged slot, generation logs are not among the files `check_appended_file_tails` reports), so the
message names the way out directly instead of sending you to `doctor`: the ref pointer index names the
rebuild (`prikk doctor --rebuild-pointer-index --plan-only`, then the real run — the remedy is the same
as a damaged slot's, since the rebuild reads neither); the received index and the trust policy
container name a copy of this repository's whole `.prikk/` directory from a backup taken before the
damage (the trust policy text also says to re-apply every trust change made since).

### `warning: <container>'s generation log names no live slot; slot <X> was deduced from the entries (…)`

0.50.0 step 1 Part E4, corrected by handoff 165 (019 §5.7; 020 §3.1). Seen from `prikk verify` or
`prikk doctor`, when a compacting container's generation log reads as empty or absent — not damaged,
not a tail, genuinely nothing — while the *other* slot (`b`) holds real data. Slot `b` is never
written except alongside the one generation record that names it live, so this shape can only mean a
compaction (or, for the ref pointer index, `prikk doctor --rebuild-pointer-index`'s own rebuild)
genuinely happened and the record of it was lost afterward — an accidental deletion, or a partial
restore from backup.

**This is a warning, not a refusal, when content *can* decide: every ordinary command already
resolves it correctly.** Content is tested in **both directions** (handoff 165 corrected Part E4's
own rule, which tested only one): slot `a` is stale beside `b` — or `b` stale beside `a` — when
either slot equals, or is a prefix of, a compaction of some earlier prefix of the other's own history
(a crash before a switch was recorded, or a write cut short), or when the other slot starts with a
full compaction of it and simply kept taking writes after. Whichever one direction holds names the
live slot — covering a crash between a compaction's own new-slot write and its generation record, a
partly written slot, and a crash that leaves a slot live but still taking ordinary writes afterward (a
new branch, a revocation), without losing those writes or reinstating what they revoked the way
comparing only against the stale slot's *current* content (an earlier version of this rule) could.
Both directions holding and the two slots folding to the *same* entries means either reading is
correct (reported as "both slots agree"). Only when **neither** direction holds, or both hold while the
folds **disagree**, does the deduction genuinely fail — see the next entry; this is distinct from one
of the two slots being damaged, which refuses too but for an unrelated reason (the container's own
damage text, not this one). A restore from the recovery log refuses outright in this ambiguous-or-
damaged state instead of deducing, since it is a deliberate writer and a stale meaning file could
otherwise compare unchanged and pass.

**The way out, named in the warning itself.** For the received index and the trust policy container:
run the exact command it names — `prikk compact --received-index` or `--trust-policy`. It resolves
the identical way, saves the slot it is about to overwrite and the generation log as one recovery
run first (both saves landing before either file is written), then writes a fresh generation
record, ending the deduced state for good. **For the ref pointer index, `compact --pointer-index`
instead refuses outright here** (Q2 review): the warning names `prikk doctor
--rebuild-pointer-index --plan-only`, then the real run, which re-derives the whole index from the
ref log directly, without reading either slot as live — this is the pointer index's only way out of
this state now, not merely one option among others.

### `error: ambiguous generation log: <container>'s generation log is lost, and its two slots fit two different histories; …`

Handoff 165 Q1b (020 §3.1, Q1 review). Seen from the same commands as the warning above, when
content genuinely **cannot** decide: either neither of the two slots relates to the other at all (not
a shape any real compaction sequence produces), or both relate and their folds disagree. The Q1
review proved this is not a gap in the rule but a real property of the state: two equally honest
command histories — add a key, compact, remove it; or compact again, then add the key back — can
leave *byte-identical* slot files with opposite answers on whether that key is trusted. Once the
generation log that would have told them apart is lost, no rule that reads only the slots can be
right in both histories, so refusing is the only honest answer. This is a distinct, typed error
(`PrikkError::AmbiguousGenerationLog`, not `Integrity`) — nothing here is corrupt. `doctor` raises
`PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS`, printed first, before the current-branch warning and any
`PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE` error the same ambiguity also causes.

**The way out, named in the message itself:** for the ref pointer index, run `prikk doctor
--rebuild-pointer-index --plan-only`, then the real run — it re-derives the index from the ref log,
never reading either slot, so the ambiguity does not touch it. For the received index and the trust
policy container, 0.51.0 adds a second way out, named first: `prikk compact --received-index
--keep-slot a|b --plan-only` (or `--trust-policy`) prints each slot's own entry count and folded
state — for the trust policy, the keys trusted in one slot and not the other, by name — and which
slot content would deduce, or "ambiguous: prikk will not choose," before anything is written. The
user knows which history is theirs; running the real command (without `--plan-only`) saves the
slot it overwrites and the generation log, as one recovery run, before writing anything. A whole-
`.prikk/` backup taken before the generation log was lost stays the second way out (the trust
policy text also says to re-apply every trust change made since that backup) — and the only one
left for either container once the generation log is lost *and* the chosen slot does not decode
cleanly (`--keep-slot` refuses on a damaged chosen slot, naming that fact, rather than guessing).

### ``error: integrity error: the ref pointer index's live slot is not recorded; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index` first``

0.50.0 step 1 Part E3/E4 (019 §5.7), corrected by Q2b (H1 ruling item 2). Seen from `prikk doctor
--recovery-restore` (plan or run), when the entry being restored names a meaning file in the ref
pointer index or the ref log, and the pointer index's own generation log names no live slot
(deduced or ambiguous alike). Unlike an ordinary read, a restore does not deduce here: it is a
deliberate writer, checking that a meaning file's state still matches what the entry recorded
before trusting it, and a stale meaning file in this exact state could compare unchanged and let a
restore through that should not proceed. The message used to name `prikk compact --pointer-index`
as the way out; that command now refuses outright in this exact state, so it would just hand back a
second refusal — the rebuild is named instead, for either sub-case. Run it, as the message says,
then retry the restore.

### `error: integrity error: <container> has a damaged entry; run doctor before reading`

Seen from `trust maintainer add` or a commit, naming the trust-key or author-key container, for
either of two reasons (RFC 164 Rule A, §9 and §9.2): a **sound** record follows damaged bytes further
into the file, or the **last** record is itself *complete* (its checksum verifies against this
format's own real magic and version, whatever its own stored header fields say) but its envelope or
checksum still fails. Neither is a tail — see the generation-log entry above for why a complete
record is never one, whatever its position; a genuine tail (trailing zeros, garbage, or a torn prefix
at the *end* of the file, with nothing sound after it, and not itself a complete record) reads as one
of the four "incomplete tail" entries above instead, repaired by `prikk doctor --repair-tails`.
**`doctor` has nothing that repairs interior damage in either container** — `--repair-tails` refuses
on it, the same way every other covered file's own repair does, rather than guessing which bytes are
safe to remove, or silently reverting the decision (a trust adoption, a revocation) the damaged
record carried. This entry gives no truncation advice: there is no offset here promised to be safe to
remove. If you believe the bytes after some offset really are nothing but trailing garbage from an
interrupted append (not a complete, corrupted record), run `prikk verify` first and read its own
report carefully before deciding to truncate anything by hand; when in doubt, back the file up and
ask before changing it.

### ``error: integrity error: ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index` ``

0.50.0 P3c (019 §2.2, §4.4). Seen from `verify`, `doctor`, `branch list`, or anything that resolves
the current branch, for the identical two reasons the entry above names, but for the ref pointer
index specifically — which, unlike the trust-key and author-key containers, *does* have a way out:
the plan, then the rebuild for real, re-derives the index from the ref log directly, never reading
the damaged slot at all. Before 0.50.0 the message said only "run doctor before reading," which
reads this exact container the exact same way and so answers with the identical failure again — the
rebuild is what actually clears it. `doctor`'s own `PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE`
issue prints first, before the current-branch warning and any `PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE`
error the identical damage also causes — each of those now names this issue instead of the generic
stage-incomplete sentence (which, since 0.57.0, says what is true instead of "inspect the failing stage").

### `error: integrity error: received-ref index has a damaged entry; no repair exists -- preserve the repository; the way out is a copy of this repository's own \`.prikk/\` directory from a backup taken before the damage` (or the identical shape for the trust policy container, which adds re-applying every trust change made since)

0.50.0 P3c (019 §2.2, §4.4). Seen from a `bundle import`, `sync accept`, or `trust maintainer
add`/`remove`, for the identical two reasons as the entry above. Unlike the ref pointer index, there
is no rebuild for either of these: neither container is re-derivable from anything else this
repository holds (the received index is the only record of what was received; the trust policy
container's own history is not reconstructable from the keys alone). The message says this plainly
and names a copy of the **whole** `.prikk/` directory, never a single file, as the way out: the two
slots and the generation log are one set, and restoring the slots alone could leave a log naming a
slot the restored copy disagrees with. For the trust policy container specifically, an older copy
could re-trust a key that was revoked since — the message also says to re-apply every trust change
made since that backup. Both replace the same circular "run doctor before reading" the pointer index
used to share with them, and `doctor`'s own dedicated issue for each prints first, the same as the
pointer index's own.

### `error: integrity error: object <id> references missing <role> <id>`

Seen from `verify` (and anything that calls it, such as `doctor`) after a `bundle import` was
interrupted by a crash partway through, when the object making the dangling reference is itself
reachable from committed state (an unreachable one is a harmless remnant instead — see
`PRIKK-DOCTOR-UNREFERENCED-REMNANT` below, which now uses the same canonical form). Exact wording
varies with what was missing when the crash landed, but the shape is always `object <owner>
references missing <role> <id>`:

- `object <id> references missing snapshot blob <id>`
- `object <id> references missing block patch <id>`
- `object <id> references missing parent block <id>`
- `snapshot of Block <id> names Blob <id> for <path>, which is missing`
- `lifecycle replay: blob <id> required for a state effect is missing`

An unreachable owner producing the identical dangling reference is not an error at all, just a
warning naming the same two objects in the same form:

```text
warning [PRIKK-DOCTOR-UNREFERENCED-REMNANT]: object <owner> references missing <role> <id>
```

In 0.48.0 and earlier, `bundle import` wrote the objects it carried in the bundle's own order, not
in dependency order — across object types, and, within the same type, a child block could be listed
before its own parent — so a crash partway through could leave a Block durable while something it
names is not. **None of `doctor`'s three repairs (`--repair-wal-tail`, `--repair-index`,
`--repair-pointer-index-tail`) clears this** — they do not know this shape. **The way out is to run
the same `bundle import` again**, with the same input: every object it carries is content-addressed,
so the retry only writes what is still missing, and this cleared the state in every case reproduced
(25 of 25). Fixed in 0.49.0: `bundle import` now writes objects in full dependency order (across and
within kinds), so an interrupted write can no longer produce this shape. `sync accept` is ordered the
same way now, for the same reason.

**0.49.0: this error now fires only when the Block making the dangling reference is itself reachable
from committed state** — a ref, a received pointer, a queued patch, or a sealed block reached from
them (RFC 164 Rule E). A Block nothing reaches this way is an **unreferenced remnant**, reported as a
warning instead — see the next entry.

**If this came from `prikk show` on a sealed block, under 0.52.0 or 0.53.0, specifically on the
second (or a later) consecutive `EditText` of the same file** — `lifecycle replay: blob <id>
required for a state effect is missing`, from `show` alone, in either its text or `--format json`
output — this is not the interrupted-import damage the rest of this entry describes. It is a read
bug in `show`'s own sealed-block fold, fixed in 0.54.0 (CHANGELOG, `### Fixed`): the stored history
is sound, `prikk verify` exits `0` the whole time, and no repair is needed or possible for it. The
way out is to upgrade to 0.54.0 or later; running any of this entry's repair steps on a repository
that only has this symptom fixes nothing, because nothing is actually damaged.

### `warning: <owner type> <id> references missing <missing type> <id> (<role>) -- re-run the import if you still have the bundle; otherwise it is harmless`

Seen from `verify` and `doctor` (as `PRIKK-DOCTOR-UNREFERENCED-REMNANT`) for a stored object's own
dangling reference when nothing committed still needs it — not reached by any ref, received pointer,
queued patch, or sealed block reached from them (RFC 164 Rule E, 0.49.0). The same underlying shape as
the previous entry's error, told apart by reachability: a Block left behind by an interrupted `bundle
import`/`sync accept` that nothing in this repository was ever going to use is harmless debris, not
damage, and `verify` exits `0` over it. No command removes a remnant in 0.49.0; if the bundle that
produced it is still available, re-running the same import is still the way to make it whole, exactly
as the previous entry describes — this warning simply means doing so is optional, not required for
`verify` to pass. **A remnant that later becomes reachable** (a new branch created over it, say) is
reclassified as damage — the previous entry's error — on the very next run: reachability is always
recomputed fresh, never cached.

### `unreached content: N object(s) (P patch(es), B blob(s)) that nothing reaches …`

`verify` (and `doctor`, as one `info`, `PRIKK-DOCTOR-UNREACHED-CONTENT`) found Patches or Blobs that no ref, queued commit or pending patch reaches. They are what
`prikk uncommit` leaves of a commit you took back (a blob for a text file too), what `received remove` leaves of a received ref's content, and, for example, what a rolled-back block, discarded commits, or an import that was refused or interrupted after writing its objects leave.
Nothing was published under them, so there is no trust question: this is a count, not a warning, `verify` exits `0`, and nothing is wrong. No command removes them yet;
committing the same file again reuses its blob. `prikk verify --format json` lists each one under `unreached_objects`, with its `object_type`. A **block** or **ref-state** that
nothing reaches is different, and keeps its own `warning:` line (its publication trust was not checked).

### `warning: patch <id>: a path in it is outside what this version …; nothing this archive carries reaches it …`

`archive verify` found a patch in the backup whose path this version's rule refuses (a newer prikk, or 0.55.0, let it into the
repository), and no ref the archive carries reaches it, so it is held as an unreached object, as the repository's own `verify` holds
it. This is a warning, not a failure: the archive is internally consistent, `archive import` accepts it, and the receiving
repository's `verify` passes. If a carried ref **does** reach the patch, `archive verify` and `archive import` refuse the archive,
naming the path: read that history with a newer prikk.

### ``warning: the snapshot of Block <block> failed validation (…); this report replayed the whole history instead -- run `prikk verify` ``

`checkout --patch-plan`, `--patch-delete-plan` or `bundle preview` tried to start at a snapshot, and the
snapshot did not validate. The report did not use it: it replayed the whole history, and its output and
exit code are what they would have been with no snapshot. The warning is a sign of a damaged or
tampered snapshot object. Run `prikk verify`, which names the block and the finding.

### `error: precondition not met: no object <id> in the object store or the active WAL; …`

`prikk show` was given an id that names nothing here — usually a typo, or an id from another
repository. Sealed patch and block ids are listed by `prikk log`; queued (committed, not yet sealed)
patch ids by `prikk status --format json`, and `show` accepts both. Earlier releases reported this as
`error: integrity error: no object <id>`, which read as repository damage; nothing is damaged.

## Trust

### `warning: this format-9 repository holds the trust chain's anchor` (0.63.0)

`verify` prints the warning, and `doctor` reports `PRIKK-DOCTOR-ANCHOR-NOT-READ`; both exit as they would without it. `.prikk/anchor/trust.container` is there, the marker says 9, and **the trust chain agrees with it**. Format 9 holds the chain to an anchor that is there, as a prefix, and never adds to it, so what is appended from here on is not covered (0.64.0; 0.63.0 did not read it at 9, and where the chain disagrees every reader and writer of the adopted set now refuses with `PRIKK-TRUST-CHAIN-BROKEN` instead of this warning). Two things leave this: a `prikk format upgrade` to 10 stopped after it wrote the anchor and before the marker, or the marker written back to 9 by hand or by a restore of `.prikk/FORMAT` from an older copy. **Run `prikk format upgrade`.** The repository becomes format 10, whose writers keep the anchor, and which 0.62.0 and earlier refuse.

### `error: precondition not met: <type> <id> would carry at least 5 counted signatures, above the limit of 4 per object …`

An import or accept would put more than four counted signatures on one object. The operation is refused
whole and nothing is written. A MAINTAINER signature by a key adopted in this repository is not counted,
so the limit only bites on signatures this repository has no reason to trust. Ask the sender which
signatures the object is meant to carry.

### `error: precondition not met: ref-state <id> carries a MAINTAINER signature by adopted key <key id> that does not verify: … a forgery, or another maintainer using the same key id; …`

`bundle import` or `archive import` found a Block or RefState signed under a key id you have adopted,
with a signature that does not verify against the key you adopted for that id. Either the delivery
is forged, or its maintainer is a different person who happens to use the same key id — most often the
legacy id `maintainer` that every installation made before 0.45.0 shares. Nothing was written. If it is
the second case, that maintainer signs under a distinct id (`prikk key generate --out <path>`, then
`PRIKK_MAINTAINER_SEED_FILE`; or `PRIKK_MAINTAINER_KEY_ID`) and you adopt that id with `prikk trust
maintainer add --key-id <that id> --public-key <its public key>`. `bundle preview` shows the same
signature as `invalid` before you import.

### `error: precondition not met: maintainer key id <id> is not currently adopted (it was removed), but it stays bound to the public key it was first adopted with, …`

`prikk trust maintainer add` refuses a different public key under a key id that was adopted once, whether
the id is adopted now (`is already adopted with a different public key`) or was removed with
`trust maintainer remove` (this message). A key id is bound to the first key it was adopted with, because
the id travels in every signature and a changed key under a familiar id is what trust on first use
exists to catch. Re-adding a removed id with its **original** key works. For a different key, its
maintainer signs under a distinct id and you adopt that id. With `--format json` the refusal is a
`refusal-v1` document whose `refusal` is `maintainer-key-id-adopted-with-different-key` or
`maintainer-key-id-bound-to-removed-key`.

### `error: precondition not met: cannot <command>: the history of <what> holds records this repository does not trust (…). Ways out: …`

**0.66.0.** `seal`, `sync seal`, `merge`, `branch create`, `tag create` and `sync adopt-tag` build on nothing the repository does not trust.
Nothing was written. The ways out are chosen by the first finding's kind, as for `branch reopen` (below). For a key removed by mistake, or
whose holder left: `prikk trust maintainer add` it, `prikk trust maintainer retire` it, and run the command again. For a compromised key,
start a new branch from the block the message names.

**A repository with no trust chain (format 8 and older; `prikk format show`)** cannot record a retirement, so `retire` refuses there and needs
`prikk format upgrade` first; and `format upgrade` refuses while `prikk verify` does not pass. Since 0.67.0 the message says so, in the order that
works: add the key back, `prikk format upgrade`, retire the key, and run the command again.

**A key that signed past its retirement point** (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`): a retirement is not undone. Since 0.67.0 the message (and `branch reopen`'s) puts
the way out that works in place first (start a new branch from the newest block the repository trusts, as for a compromised key), then the
finding, which ends in the sequence that moves the sound history to a new repository.

**If `seal` refused and you start a new branch:** the work you queued is on the old branch, and `branch switch` will not leave it. Take it back
first with `prikk uncommit <patch-id>`, newest first (`prikk status --format json` lists them), then switch and commit again. Your files stay.

A write that has to judge the whole history again (after a change of trusted keys, or an upgrade) says so first:
`note: judging the whole history this write builds on (…); this takes about 2 seconds for each 10,000 blocks`.

### `info [PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED]: the trusted-history cache (.prikk/cache/trusted-history.v1) is damaged: …`

**0.66.0.** Not a failure: the cache only saves writes from judging the same history again, it grants nothing, and `verify` does not read it.
**Since 0.67.0, `prikk doctor --rebuild-caches` removes the file** (`--plan-only` lists it first); the next write judges the history once and keeps
it again. If the note says the path *holds a directory* (or a symbolic link), prikk did not write it and will not remove it: move it out of the
way. Until you do, every write judges the whole history it builds on. If the note says the path *could not be inspected*, prikk could not read
what is there (the permissions of `.prikk/cache` or of the file): it does not call it damaged, and `--rebuild-caches` refuses it and removes
nothing. Make it readable to prikk, then run `prikk doctor --rebuild-caches` again.

### `set-aside [PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE]: … is reached only by closed branches (heads/<name>): set aside, still readable`

**0.66.0.** Not a failure: `verify` exits `0` for it, and `doctor` lists it as information. A key you removed (or retired) had signed records that
only a closed branch holds. `prikk extract --ref heads/<name> <dir>` reads its files. Nothing builds on it: `branch reopen`, `branch create`, `merge`
and `tag create` refuse. If the key was removed by mistake, add it back and retire it. If `verify` **fails** on such a record instead, something
else still reaches it: an open branch, a tag, or a received ref (`prikk branch list --all`, `prikk tag list`). Or the removed key is the one that
closed the branch: a close counts only when a key that counts signed it, and a closed branch cannot be closed again.

### `error: cannot reopen heads/<name>: its history holds records this repository does not trust (N finding(s); the first, <finding code>: …). Ways out: …`

**0.65.0.** `prikk branch reopen` judges the whole history of the branch, not only its tip, with the check `prikk verify` makes. A block anywhere in it
(a middle one as much as the last) is one the repository does not trust. Nothing was written. The message counts the findings, quotes the first as
`prikk verify` words it, and **since 0.66.0 gives the ways out by that finding's kind** (0.65.0 gave the removed key's words for all of them).

`PRIKK-TRUST-PUBLICATION-UNTRUSTED`, a key that has since been **removed** from the trust store, by what happened to the key:

- **The key was removed by mistake, or its holder simply left:** add it back (`prikk trust maintainer add`) and then `prikk trust maintainer retire` it, which keeps what it
  signed (a retired key's earlier work verifies) and refuses what it signs next. Then run `prikk branch reopen heads/<name>` again; `prikk verify` reports `0`.
- **The key was compromised:** **do not add it back**, not even to retire it: that would trust everything it signed, possibly including an attacker's work. Leave
  `heads/<name>` closed. The message names the block to start from: **the newest block of the branch whose whole history this repository trusts**, computed the way
  `prikk verify` judges (every block behind it, a merge's second parent included). Make the branch from it, `prikk branch create heads/<new> --from <block>`, and make
  it current with `prikk branch switch heads/<new>`; the closed branch is untouched. **When no block of the branch is free of that work** (the key signed the first
  block, or every block builds on its work), the message says so and names no command: leave the branch closed.

The other kinds offer no key change, because none helps. Each also names the block to start a new branch from, as above:

- `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`: the block was signed by a **retired** key after its point. A retirement is not undone.
- `PRIKK-TRUST-PUBLICATION-UNTRUSTED` on a record with **no maintainer signature at all**: restore `.prikk/` from a sound copy, or start a new branch.
- `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`: a signature **does not verify**, so the record was damaged or altered: restore `.prikk/` from a sound
  copy, or start a new branch.

### `trust-record-exists: … an import of another file was started here and not finished (.prikk/trust/import.journal names it …)` (0.63.0)

A `trust import` was killed part-way, and the stage you are importing into still holds its journal, `.prikk/trust/import.journal`, which names the file that started it by the SHA-256 of its bytes. `prikk doctor` reports it as `PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL` (a warning; `prikk verify` does not), with the hash; the refusal of a different file says the same. **Nothing is at risk: the stage was fresh, and nothing else was written to it.** There are two ways on, and the refusal and `doctor` name both:

```sh
prikk trust import <the file whose sha256 is the hash named>   # completes the import, or removes the journal if everything was written
prikk init <new-dir>                                           # or start a new stage, and import into that
```

**Do not remove the journal by hand over a partly written stage:** the stage then holds a prefix of a trust record with no journal, which refuses every file. There is no command that removes it, by design: the stage is disposable.

## Sync and bundles

### `error: integrity error: patch-exchange accept: object <id> changed between validation and writing -- <done> of <total> objects were already written, …`

`sync accept` reads the artifact file twice: the first pass validates and admits every object and keeps only a digest of each frame, the second writes each object after checking that its frame still has that digest. The file changed between the two reads (a copy still being written, a sync tool, an editor), so the changed object was refused before it was written, exit `1`. The objects written before it were each validated and admitted first, so they are safe to keep.

**The way out is to run the same `sync accept` again once the file is stable**: an object already stored is recognised and skipped, and the rest are written. If the artifact is on a drive that another tool is touching, copy it to a local path first. Through 0.57.0 the file was read once, so this case could not arise.

### `error: integrity error: existing container record for <id> differs from candidate -- this repository is format 6, …`

Someone sent you an object you already hold, carrying signatures yours does not — a second signer of the
same patch or block. A format-6 repository holds one record per object, so it cannot keep both; format
7 merges the signatures into one object. Check that every prikk that opens this repository is 0.45 or
newer (older binaries refuse a format-7, format-8, format-9 or format-10 repository at open; the upgrade moves the repository to format 10, which 0.62.0 and earlier refuse), then:

```sh
prikk format upgrade
```

and repeat the import or accept. `format upgrade` verifies the repository first and changes only the chain's anchor (and its witness, where there is none) and the
`FORMAT` marker; running it on a format-10 repository changes nothing.

### `error: precondition not met: this bundle declares repository format 8, and this repository is format 7; …`

A bundle or an archive (the message says which) was exported from a **format-8** repository, which may hold non-ASCII paths, and
this repository is format 6 or 7, which cannot. Nothing was written. A new repository is created at format 10, so an older one
that receives work from a newer one meets this. The message names the way forward, and it is the same one `commit` gives for a
non-ASCII path:

```sh
prikk format upgrade
```

then repeat the import. `format upgrade` verifies the repository first and changes only the chain's anchor (and its witness, where there is none) and the
`FORMAT` marker, and there is no downgrade: a prikk older than this one (0.62.0 and earlier) cannot open the repository afterwards. Every artifact from a format-8,
format-9 or format-10 repository declares 8, even one with only ASCII paths, because the declaration is the repository's (formats 9 and 10 add only the trust chain and its
anchor, which never travel). `bundle verify` and `archive
verify` need no repository and still pass; `bundle preview` gives the same refusal as `bundle import`. Under `--format json`, the
three import and preview commands print a `refusal-v1` document with `"refusal": "repository-format-too-old"`.

### `error: bundle declares repository format 9, which this build does not know how to read; … so this is not damage …`

A bundle or an archive (the message says which) names a repository format this prikk does not know. This is not damage: the file's
checksum was sound, and a different, newer prikk wrote it. (An archive's message used to begin `malformed persisted data:`, which
read as damage.) `archive verify` always refused an unknown number; the bundle's was only informational before 0.57.0. Use a prikk
that knows the format, or export again from a repository this prikk can read. Under `--format json`, `bundle import`, `bundle
preview` and `archive import` print a `refusal-v1` document with `"refusal": "outside-version-rule"`.

### `error: precondition not met: sync seal <ref>: claim <id> builds on block <id>, which <ref> does not reach …`

`sync seal` was asked to put a claim's patches on `<ref>`, but the claim was made on top of a block
that `<ref>`'s tip does not reach: `<ref>` has no history yet, or is behind that history, or is on
another line. Sealing it there would drop the history the claim was made on (a branch carried without
its earlier files), so nothing was written. The message names the next step. When a local branch
already holds that history, create the ref from it (`prikk branch create <ref> --from <branch>`; for a
ref that exists, create a new branch from it and seal onto that) and run the same `sync seal` again.
When no local branch holds it but the claims for that history are already accepted here (`prikk sync
pending` lists them), the message names those claims in lineage order, one
`prikk sync seal <ref> --claim <id>` per claim; run them in that order, then the refused command again
(a claims file that `sync accept --claims-out` wrote seals them in order too). When neither a branch
nor the claims are held, carry the branch it belongs to first (`sync have`, `sync build`,
`sync accept`, `sync seal` for that branch), then create `<ref>` from it. See [Sync](sync.md).

### ``error: precondition not met: bundle import: this delivery classifies as `rollback` against remotes/<name>'s current pointer -- refusing …``

`bundle import` and `archive import` compare what they are given with the received pointer they would
replace, and refuse a delivery that is a `rollback` (older than what you hold), `diverged` (both sides
moved) or `does-not-connect` (no shared history), before writing anything. Nothing is wrong with your
repository; the delivery is not an extension of what you have. If you want it anyway — restoring an
older backup, say — pass `--allow-non-fast-forward`.

## Locks and crashes

### `error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published`

Something other than this command renamed, replaced (with an empty directory or a symlink) or removed a directory under `.prikk` that
the command had open: a backup or sync tool, a script, a person. The command noticed just before it would have published, and
refused: no ref, pointer or queue entry was written, exit `1`. Nothing it published earlier is affected.

**The way out is to run the command again.** Then run `prikk verify`: if the moved directory was one of the containers (`containers/patch`,
`containers/block`, …), the repository is damaged by the move itself, whatever was running, and `verify` fails (`index names container …
which does not exist` for a renamed, emptied or removed one); restore the directory from where it went (a rename can be undone) or from a backup. If nothing moves the
directory again, the second run succeeds. See [Directories Held While a Lock Is Held](../reference/concurrency-locking.md#directories-held-while-a-lock-is-held).

### `error: precondition not met: another command is publishing <ref> (pid N, from its lock)`

A ref's pointer is written before its log record (`branch create`, `tag create`, `sync adopt-tag`, `merge`, `seal`, `sync seal` and the archive and bundle landings all publish this way), under the ref's lock. For the moment between the two writes the pointer **leads** the log: the same bytes a crash leaves behind. Since 0.58.0 a command that finds a lead looks at that lock: if the process that took it is **still running** (a definite answer from the same judge `prikk unlock` uses), the publication is **in flight**, not interrupted, and the command refuses before writing anything with this message. **Run the command again when the other one finishes.** (Since 0.59.0 a writer waits for it first, up to 5 seconds, and says on stderr after one second what it waits for; the refusal then ends `(waited 5 s: the other command is still publishing)`. `PRIKK_LOCK_WAIT_SECONDS=0` refuses at once. See [waiting for a holder that is running](../reference/concurrency-locking.md#waiting-for-a-holder-that-is-running).) `prikk ref complete <ref>` says the same (`is being published by another command right now`) and does not try to finish it from under its publisher; `prikk verify` reports `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` as information and exits `0`, and `doctor` lists it as `info`.

If the holder is gone (killed, or its lock outlived it) the answer is the interrupted-publication one below, and the message now adds what was said about the lock that is still on disk ("the lock it took is still on disk: its holder does not appear to be running: …"). A holder that cannot be judged (a lock taken in another pid namespace, on another machine, by an older prikk, or still being written) is **not** called in flight: only a holder that appears running is.

### `error: precondition not met: the pointer and the log of <ref> disagreed when this command checked and agree now; run this command again`

A command (`seal`, `sync seal`, `branch`, `merge`, `tag create`, `uncommit`) was refused because another command's publication of `<ref>` was between its two writes when this one looked, and the publication had finished by the time the refusal was worded. Nothing is wrong and nothing was written. **Run the command again.** (Through 0.58.0 this moment could surface as `repository mutation is blocked by incomplete ref publication; … use signer-backed seal retry`; that sentence now means what it says.) If the command refuses again with the same words every time and no other prikk command is running, run `prikk verify`.

### `error: repository has interrupted or divergent ref publication state`

Seen from `verify` after `branch create`, `tag create`, `sync adopt-tag`, `merge`, or `seal` was
interrupted by a crash partway through publishing a ref: the ref's pointer names a `RefState` the
ref log has not yet confirmed (a "pointer lead"). `--format json` and `doctor` name one of two codes,
and they mean different things.

**`PRIKK-VERIFY-REF-POINTER-LEADS-LOG`** — the lead is **completable** (RFC 165 R4): the leading
`RefState` verifies under the current trust policy, chains cleanly to the log's own tip, names a
target that exists, and, if the interrupted publication consumed the active WAL (`seal`/`sync seal`),
the retained WAL evidence still matches it. `verify`'s own detail line names the way out directly
(019 §5.2: `verify` prints only its own message, never a separate recommendation the way `doctor`'s
issues do), with and without a tail on the ref log container itself:

```text
ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG]: authoritative pointer leads committed ref log by one transition; run `prikk ref complete <ref>`
ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG]: authoritative pointer leads ref log by one transition with <N> incomplete trailing byte(s); run `prikk ref complete <ref>`
```

`doctor` recommends the same thing, `prikk ref complete <ref>`. **One state names the `seal` first (0.59.0):** a `seal` stopped between its pointer and its ref-log record leaves the pointer one transition ahead **and** a queue that is exactly the patches of the Block the pointer names. `verify`, `doctor`, the writers' refusal (`commit`, `branch create`, `tag create`, `merge --into` and the rest) and `status --format json`'s `already_sealed.route` then all say the same first step, `prikk seal --allow-no-audit`: it finishes the publication and the queue, and needs a maintainer key adopted here. `prikk ref complete <ref>` would finish the publication alone, needs the same key (it refuses without the maintainer seed, with `--plan-only` too), and leaves the `seal` still due (`verify` then reports `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING` until it runs); both orders end at the same tip. A lead with no queue sealed into it keeps naming `ref complete`. Retrying the same command does not finish it:
`branch create`/`tag create` still answer "already exists" (the ref *was* durably created — unless
the pointer itself also reports a completable lead, in which case the refusal itself now names
`ref complete`), and `merge` refuses before gathering evidence rather than building on a pointer its
own log has not caught up to.

**`PRIKK-VERIFY-REF-DIVERGENCE`** — the lead fails one of those conditions (an untrusted or revoked
signer, a broken chain, a missing or wrong-kind target, mismatched WAL evidence, or damage elsewhere
in the ref log or pointer index). Three distinct shapes land on this one code, each with its own
detail line:

```text
ref-publication [PRIKK-VERIFY-REF-DIVERGENCE]: format-2 ref log leads the authoritative pointer
ref-publication [PRIKK-VERIFY-REF-DIVERGENCE]: format-2 ref pointer is missing while committed log history exists
ref-publication [PRIKK-VERIFY-REF-DIVERGENCE]: ref-log chain or sequence diverges for <ref>
```

The first two are legacy format-2 shapes (format 6/7 repositories cannot produce them through any
normal command — pointer-then-log write order makes them unreachable); the third is a genuinely
broken chain. `doctor` recommends manual recovery only; preserve the repository and ask before
changing anything.

**`prikk ref complete <ref>`** finishes a completable lead: it appends one more signed `RefUpdate`
record to the ref log, matching the state the pointer already carries, through the exact same write
`seal`'s own DC-38 retry uses (never a new code path for the append). **Any adopted maintainer key
may complete it, not only the one that started it** — the leading `RefState` is already signed by an
adopted maintainer; the completer's own key only signs the log record, so a different operator can
finish a crash another operator's command left behind. `--plan-only` prints what it would do (the
leading state, its target, the log sequence it would append at, and which key would sign it) without
writing anything. `seal`'s own retry of the same ref is unaffected — DC-38's natural-retry mechanism
still completes a `seal`-shaped crash through its own existing path, and `ref complete` refuses a ref
that is not actually a pending completion (already caught up, or not published at all) the same way.
Measured for `merge`: 10 of 300 kills on 0.48.0, 16 of 300 on the build carrying 0.49.0's own
dependency-order fix (the two are unrelated defects reached through different commands); every one of
those crash states is now either completable (`ref complete`) or named as a genuine divergence.

A complete damaged ref-log record (never a tail, RFC 164 §9.2) refuses any of `seal`/`branch create`/
`tag create`/`sync adopt-tag`/`merge`/`ref complete`/the rebuild below, identically:

```text
error: integrity error: the ref log has a damaged record at byte offset <N>: <checksum/decode detail>; this is not an incomplete publication and no seal retry resolves it -- the way out is a copy of a sound repository, not a repair
```

#### `prikk doctor --rebuild-pointer-index` (RFC 165 R5)

The other way out: re-derives the ref-pointer index from the ref log directly, structural and never
trust-filtered (no signature is re-checked for a record already durable in the log — only a *current*
lead re-enters trust, exactly as above). Where `ref complete` finishes one ref's own pending
transition, the rebuild recovers the whole pointer index when *it* — not the ref log — is what is
damaged or untrustworthy: a flipped byte in a pointer record, a stale fallback behind the log, or a
lead that turns out not to verify at all.

`--plan-only` prints the same plan a real run writes from (K1), per ref: its state before and after,
and every lead it would drop or restore:

```text
heads/main: <before> -> <after>
restored from the log: heads/main (RefState <id> was stale, behind the log)
dropped lead: heads/topic (RefState <id>) -- the leading RefState's signature does not verify under the current trust policy: <detail>
```

**"Restored" and "dropped lead" are never the same claim.** A pointer *behind* the log — commonly a
damaged newest pointer-index record, read as an older, already-log-confirmed entry instead — is
*restored*: nothing authorized is discarded, the ref simply ends where the log already soundly
confirms. A pointer genuinely *ahead* of the log that fails RFC 165 R4's own rule is a *dropped
lead*: a real, signed transition the rebuild refuses to carry forward, because it cannot verify.

It refuses, writing nothing, over the same ref-log damage/tail shown above, or over **any** completable
lead anywhere in the repository (complete it first — overwriting it would drop an authorized
transition, the one thing this verb must never do):

```text
error: precondition not met: <N> ref(s) have a completable lead; run `prikk ref complete <ref>` first -- a rebuild would drop an authorized transition: <ref list>
```

A damaged pointer-index record is **not** a refusal reason — serving past it is the rebuild's own
purpose. Structural, no signing: a history entirely signed by a key later revoked is unaffected (the
rebuild moves no ref on trust grounds alone), but a *lead* signed by a revoked key is dropped, named,
same as any other failed condition.

### `error: precondition not met: repository mutation is blocked by incomplete ref publication: …` (0.59.0)

A command that publishes (or `trust maintainer add`/`remove`, `rollback-draft`, a `doctor` repair) found the ref stores in a state it will not write over. Through 0.58.0 one sentence covered every such state and ended `use signer-backed seal retry`, which is not a command. Each state now says what it is and the command that clears it:

| the sentence says | what it is | the command |
|---|---|---|
| `run \`prikk ref complete <ref>\`` | an interrupted publication: the pointer leads the ref log by one sound transition | `prikk ref complete <ref>` |
| `… and the queued patches are already sealed in block <id>; run \`prikk seal --allow-no-audit\`: it finishes the publication and the queue, and needs a maintainer key adopted here; \`prikk ref complete <ref>\` would finish the publication alone …` (0.59.0) | the same lead, and the queue is exactly the patches of the Block the pointer names: a `seal` stopped between its pointer and its ref-log record | `prikk seal --allow-no-audit` (it finishes both; `ref complete` first leaves the `seal` still due) |
| `the ref pointer index has a damaged record; run \`prikk doctor --rebuild-pointer-index --plan-only\`, then …` | a pointer-index record failed | `prikk doctor --rebuild-pointer-index --plan-only`, then without `--plan-only` |
| `a seal stopped after it published … run \`prikk seal --allow-no-audit\`` | the queue is exactly the patches of a block its ref already points at | `prikk seal --allow-no-audit` |
| `the ref log is ahead of the pointer index for <ref>; run \`prikk doctor --rebuild-pointer-index --plan-only\`, then …` | the pointer index is older than the log, or lost its record of the ref | `prikk doctor --rebuild-pointer-index --plan-only`, then without `--plan-only`. It refuses a pointer the log does not hold (a fork) or one more than one transition ahead, and says so |
| `<ref> names RefState <id>, which this repository does not hold; no command repairs a missing RefState in place: restore a sound copy …` | the object is in no container (the same sentence is printed by every command that reads it, with the `integrity error:` prefix) | none: the sound-copy sequence (`prikk setup <new-dir>`, `archive verify`, `archive import --adopt`). `doctor --repair-index` and `--rebuild-pointer-index` do not restore it |
| `run \`prikk verify\`, which names the way out of this state` | a state the sentence cannot name (a pointer the log does not hold, a pointer more than one transition ahead, a lead the completion rule refuses) | `prikk verify` (and `prikk doctor`) print the way out: no command in place, then the sound copy |

A file left in `.prikk/refs/tmp` no longer refuses a writer (0.59.0): nothing writes one and nothing reads one. `prikk verify` still warns (`PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`, exit 0) and names the way out: `prikk doctor --remove-ref-candidates --plan-only`, then `prikk doctor --remove-ref-candidates`. The one refusal left is `another command is publishing <ref> (pid N, from its lock); run this command again when it finishes`: run it again. A directory or a symbolic link in `refs/tmp` does not refuse a writer either, but `prikk verify` fails its `refs` stage for it (`unexpected non-file in ref candidate directory`) and prints a way out: for an empty directory the same two commands; for anything else, no prikk command (prikk never wrote it): look at what it holds, then remove it yourself.

### `error: lock conflict: active lock already exists: <path> -- run prikk unlock to list held locks, …`

*(A lock whose holder appears to be running reads `… -- its holder, pid N, appears to be running: wait for that process to finish, then run the command again`, 0.63.0: it does not name `prikk unlock`, which refuses such a holder. The rest of this section is for the sentence above, a holder that is gone.)*

Another prikk process is writing this repository, or one that was writing it died and left its lock
file. **Since 0.64.0 that includes a killed `checkout` of either materializing kind, `mv` or `branch close`:** clear the
lock as below, then run what `prikk status` or `prikk doctor` names (for a stopped checkout), the same `mv` again, or the
`branch close` or `ref complete` again. The message is the same for the active-session lock, a ref lock and a container lock, and names
the file. `prikk unlock` lists every held lock with the recorded process id and start time and whether the process
that took it still appears to be running; `prikk doctor` reports each one as `PRIKK-DOCTOR-HELD-LOCK`. Wait for a
live process to finish: since 0.59.0 a writer does this itself for up to 5 seconds (`PRIKK_LOCK_WAIT_SECONDS`, `0` for none) and the message then ends `(waited 5 s: pid N still appears to be running)`; a holder that does not appear to be running is never waited for. Clear a lock (`prikk unlock --lock <path>`) only after you have confirmed the
process that held it is gone: a lock that `appears running`, and one whose liveness is `unknown` (another PID namespace or
machine, an older prikk, a body still being written), are refused by `prikk unlock --lock <path>`, even with `--yes`, unless
you pass `--force`, which clears them anyway and can corrupt what that process is writing; only a lock that `does not appear
to be running` is cleared by `--yes`, and even that is not proof, so confirm it yourself. The three words
are defined once, with what each platform records, in
[Concurrency and locking](../reference/concurrency-locking.md#what-the-three-liveness-words-mean).

**A lock whose body is empty or cut short** is what a writer leaves when it is killed while creating its lock. `prikk unlock` lists it
as `liveness: unknown: the lock body is incomplete: still being written, or damaged; not proof it is safe to clear`, and
`prikk unlock --lock <path> --yes` refuses it (exit `1`, naming `--force`). Once you have confirmed that no prikk process is using the
repository, `prikk unlock --lock <path> --force` clears it (exit `0`) and the next command runs. (A lock that is still being written
by a live writer reads the same for the instant it takes, which is why `--yes` does not clear it.)

### `seal stopped after it published, before it cleaned the queue`

A `seal` killed after it published its Block, and before it emptied the queue, leaves the queue holding exactly the
patches the Block already sealed. Nothing is lost and nothing is damaged. The readings:

- `prikk verify` and `prikk doctor` report `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`; `doctor`'s way out is headed
  `a seal stopped after it published, before it cleaned the queue` (through 0.57.0 the heading read `a ref's pointer
  and log disagree`, above a finding that said they agree);
- `prikk status --format json` exits 0 and carries `queue.already_sealed` with the Block's id and the route (through
  0.57.0 it exited 1 with `lifecycle replay: … node_id is already live`; plain `status` always worked);
- `prikk uncommit` refuses and names the same seal: `… the queued patches are already sealed in block <id>; run
  `prikk seal --allow-no-audit`` (through 0.57.0 it said `use signer-backed seal retry`).

**The way out is `prikk seal --allow-no-audit`**: it finishes the cleanup and publishes nothing new.

#### A stale `ref-name` file with an empty queue

`doctor` reports it as `info` (`PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS`, or `…-MALFORMED-DEBRIS` when the file is
damaged), and `verify` prints `note: active WAL ref metadata exists but the active WAL is empty; the next `prikk
commit` replaces it`. There is nothing to do: the next `commit` replaces the file, sound or malformed (measured).
Through 0.57.0 both were `warning`s that said no repair was required, a warning with no action.

## Something not listed here

Run [`prikk doctor`](tutorial.md#doctor) — it is the diagnostic-first command, and its recommendation
lines usually name the next step. If it does not, the message is real (Prikk does not invent
placeholder diagnostics) but this page has not caught up with it yet.

# Recording Your Work

`prikk commit` records what changed in your worktree as one patch, signed with your author key, and queues it in the active WAL. `prikk seal` publishes the queue. Every option and refusal of `commit` is at [`commit`](../reference/commands/record.md#commit).

```sh
prikk commit -m "record changes"
# on a branch that has no history yet (see Baseline below):
prikk commit --ref heads/topic -m "start topic"
```

`prikk setup` wrote your author seed to the key directory (`~/.config/prikk/author.seed`), where `commit` looks for it: there is nothing to export. To sign with another seed, set `PRIKK_AUTHOR_SEED_FILE` to a 0600 seed file, and `PRIKK_AUTHOR_KEY_ID` to override the key-id file beside the seed. `--text-edits` and `--from-worktree` are accepted and change nothing: the kind of the existing node decides what is authored.

A worktree commit carries an author signature. What it proves, and what it does not: [Trust and Threats](../reference/trust-threat-model.md#trust-roots-and-roles).

## Taking back your newest commit

`prikk commit` queues a patch. Until `prikk seal` seals the queue, you can take back the newest one:

```sh
prikk status --format json        # lists the queued commits, with their patch ids
prikk uncommit <patch-id> --plan-only
prikk uncommit <patch-id>
```

Nothing is wrong when you do this. The patch leaves the queue and is kept in the recovery log, the files in your worktree are not changed, and the next `prikk commit` includes them. `--plan-only` says what will happen, including what the next `commit` does about each operation, and a run prints the same.

- Only the newest queued commit can be taken back. If others were queued after the one you mean, take those back first.
- Sealed history is never touched. To undo a sealed change, use [`rollback-draft`](undoing.md#undoing-sealed-work).
- If a run is interrupted, type the same command again.
- To put the commit back: `prikk doctor --recovery-restore <run>` (the run id is printed). It refuses once anything has changed after that run.
- A queued commit makes `sync seal --claim` refuse; taking it back clears that ([beside `sync seal --claim`](../reference/commands/record.md#beside-sync-seal---claim)).

The rest is at [`uncommit`](../reference/commands/record.md#uncommit).

## Baseline

Authoring compares the worktree with a baseline: the sealed history of the ref, rebuilt by replay, with the queued commits folded on top. [`worktree-status`](../reference/commands/record.md#worktree-status) shows the same comparison.

A branch that has never been published has an empty baseline. The first commit on it records every worktree file as a creation, and `prikk seal --ref heads/<branch>` publishes it as the first block of an independent history.

`commit --ref heads/topic` on a ref with no history, in a fresh repository (no branch with history has written the worktree), starts such a history from the current worktree. It does not copy `heads/main`, switch the branch or create a merge base:

```sh
prikk commit --ref heads/topic -m "start topic"
prikk seal --allow-no-audit --ref heads/topic
prikk branch switch heads/topic      # brings the current-branch pointer in line
```

In a worktree that was last written from a branch with history, the same `commit --ref` refuses:

> *refusing to commit: heads/topic is now at an unpublished (unborn) state, and this worktree was last written from Block …*

It names `prikk branch create heads/topic` and then `prikk branch switch heads/topic`. `branch create` starts the new branch at another branch's tip, not as a history of its own. For a history of its own the message names a repository of its own (`prikk setup <new-dir>`). The general rule is at [a stale path refuses `commit`](../reference/commands/record.md#a-stale-path-refuses-commit).

The queue belongs to one ref. A commit for another ref is refused while the queue is not empty, so `seal --ref heads/main` cannot publish a patch authored for `heads/topic`. The queue limit is in the [FAQ](faq.md#how-many-commits-can-i-queue-before-sealing).

## Commands that move the current branch

`merge --into` the current branch, `branch create --from` onto it, `sync seal --claim` onto it, and `archive import --adopt` and `bundle import --adopt` of a ref that becomes it write the new tip into the worktree themselves, so the next `prikk commit` finds nothing stale. Before they write anything they refuse if either of two things holds:

- **The worktree is not clean against its own record.** Commit or restore the paths `prikk worktree-status` lists, then run the command again.
- **A file is in the way.** An untracked file sits at a path the new tip's files occupy, and the refusal names it. Move it aside and run the command again.

A refused command leaves `.prikk` and the worktree as it found them. If a file appears in the way after the branch has moved (created by a process outside prikk), the error says the branch was published, names the file, and says to move it aside and run `prikk branch switch <the current branch>`, which finishes the write. An interrupted `archive import` is finished by running the same import again. The messages, and the rules for a batch of claims: [Commands that move the current branch](../reference/commands/record.md#commands-that-move-the-current-branch).

A command that moves a branch that is not the current one leaves the worktree alone, as does `rollback-draft --append-inverse` ([Undoing Sealed Work](undoing.md)).

## Operation mapping

The kind of the existing node decides what a change becomes. These are the names `commit` prints, one line per operation:

| the change | the line |
|---|---|
| a new file | `create-file` |
| a tracked file removed | `delete-file` |
| a modified text file | `edit-text` |
| a modified binary file | `replace-binary` |
| a change of the executable bit only | `change-perm` |
| a move declared with `prikk mv` | `rename-path` |

The operation that removes a file is `DeleteNode`: `checkout --patch-plan` names it so in its closing note, and `delete-node` is the spelling in `--format json` and in the plan of `uncommit`. The lines `commit` and `inverse-plan` print for it say `delete-file`. They are the same operation.

Path handling is strict: a worktree path that is not UTF-8 fails closed, and the rules for traversal, reserved names and collisions apply as elsewhere ([path and worktree safety](../reference/path-safety.md)). A path that a `.prikkignore` rule at the repository root matches is skipped by this scan: never authored, never reported ([Ignoring Files](ignore.md)).

## What `commit` does not do

- **Symlinks.** `commit` fails closed on every symlink: *worktree symlink authoring is out of scope*.
- **A change of kind.** A text node whose new bytes are not valid UTF-8 is refused (`existing TextFile cannot accept non-UTF-8 content`), and the change does not become a `replace-binary`. A binary node stays a binary node and authors `replace-binary`, even when its new bytes read as text.
- **Rename detection.** A move not declared with [`prikk mv`](#declared-move-and-rename-authoring) is a `delete-file` and a `create-file`, with a `hint:` line when the content is identical.
- **Splitting one text change into several edits.** A commit records one text operation per file ([below](#content-anchored-text-edits)).

## A file too large to share

An object over 256 MiB can be neither bundled nor archived: `bundle export` of a branch that reaches it and `archive export` of a repository that holds it refuse, and so do the imports of what they would have made. `commit` does not refuse it (a repository's own commit has no bound), and for a long time it said nothing, so the first word was the refusal of the bundle or the archive, long after. Now one note follows `commit`'s output. A file of **268,435,387** bytes (the bound less the object's 69 bytes of header) travels and gets no note; one more byte gets it:

```text
$ prikk commit -m "the recording"
recorded worktree patch in active WAL
baseline ref: heads/main
patch id: f89638070be593e070c8ecdfc6d3772cc3de6aa50ebb033ab49c41288a99e922
…
note: this file is too large to be shared or backed up: an object may be at most 268435456 bytes, which is a file of 268435387 bytes at most
  over.txt: 268435388 bytes
once sealed, `prikk bundle export` of this branch and `prikk archive export` of this repository refuse for good, and neither carries the file; a copy of `.prikk/` is the only backup of such a repository
to leave it out (`uncommit` takes back this whole commit, and alone it is a circle: the next `commit` takes the file in again):
  prikk uncommit f89638070be593e070c8ecdfc6d3772cc3de6aa50ebb033ab49c41288a99e922
then add this line to `.prikkignore`, alone on its own line:
over.txt
(or move the file out of the project)
```

The first step is a command. **`uncommit` alone is a circle**: it takes the commit back, and the next `commit` takes the file in again. The second step is a line to add to [`.prikkignore`](ignore.md), or the file is moved out of the project. The note gives the path alone, as `.prikkignore` reads it, and no shell line: a line such as `echo over.txt >> .prikkignore` joins the path to the last line of a file that has no line break at its end (`build` and `over.txt` become the one rule `buildover.txt`, and both rules are lost), and is not the same in every shell. Add the line in an editor, on a line of its own. A name that cannot be one line (a line is read without the spaces around it) gets no line: the note says to move it out of the project.

- **A file that was in the project already** gets no `.prikkignore` line: a rule never hides a tracked path ([Ignoring Files](ignore.md#where-it-binds)). The note says so, and says what works instead: after `uncommit`, a binary file at most the size the note names, or a text file changed less in one commit (a text edit holds the old text and the new in its patch, and a patch is an object too), or the file moved out of the project and its removal committed.
- **No note where it cannot help.** A file whose version before this commit was over the bound already is not named again (the commit that took it in said so), and a commit over such a file is not blamed for the patch it makes. An edit of a file sealed over the bound prints nothing.
- **It is a disclosure.** The commit is made whatever the note says, and the exit code is `0`. The note costs no more memory or time than the commit.

The same function decides for the note, the bundle and the archive, so a file the note does not name is one they carry.

## Content-Anchored Text Edits

A modified text file becomes one `edit-text` operation. It holds the one span that encloses every change, chosen by the common prefix and suffix of the old and new bytes and widened to whole UTF-8 characters. A patch names the node and the text around the span, never a byte or line offset, so no offset is part of its identity and replay needs none ([the rules replay applies](../reference/data-model-lifecycle.md#patch-and-operations)).

- Only modified tracked files are candidates, and both the baseline and the new bytes must be valid UTF-8.
- A change is never split: two separate changes to one file are one edit (`text edits: 1`).

The rules replay applies to an `EditText` that another producer wrote are in [Data Model Lifecycle](../reference/data-model-lifecycle.md#patch-and-operations).

`inverse-plan` shows the inverse of an edit: [`inverse-plan`](../reference/commands/undo.md#inverse-plan). When both sides of a merge edit the same file, the merge refuses (`Deferred`, or `Conflict` where the edits touch the same line; [Patch Algebra](../reference/patch-algebra.md#evidence-outcomes)).

## Declared Move and Rename Authoring

`prikk mv <old> <new>` is how prikk authors a `rename-path` operation. Renames are never inferred from content: comparing bytes to guess that one file is another renamed is not something prikk does. A rename comes only from a declaration.

```sh
prikk mv old-name.txt new-name.txt
```

It moves the file on disk and records a declaration. The declaration is durable, kept beside the queue, and authored into the *next* `prikk commit`, not at once. The command page is [`mv`](../reference/commands/record.md#mv).

### The four worktree states

`prikk mv` looks at existence only, never at content:

| worktree state | what happens |
|---|---|
| `<old>` exists, `<new>` does not | The file is moved and the declaration recorded. |
| `<old>` is gone, `<new>` exists | The declaration is recorded; no bytes are touched. |
| both exist | Refused: *refusing to move \<old\> to \<new\>: both paths exist, and which one is the tracked node is not prikk's to guess*. |
| neither exists | Refused: *refusing to move \<old\> to \<new\>: neither path exists in the worktree*. |

The second row is for the ordinary flow of running a shell `mv` and only afterwards remembering to tell prikk:

```text
$ mv old-name.txt new-name.txt         # already moved by hand
$ prikk mv old-name.txt new-name.txt   # records the declaration; touches no bytes
declared old-name.txt -> new-name.txt (already moved on disk; no bytes touched)
note: this declaration is authored into the next `prikk commit`; see `prikk worktree-status` to review it first
```

Where `mv` moves the file itself, its first line is `moved <old> -> <new>`.

### Beside another command

`mv` takes the active lock before it looks at either path and holds it until the move is declared, so a `commit` running at the same moment sees the move and its declaration together or neither. If the lock stays held past the wait ([Waiting for a lock](../reference/commands.md#waiting-for-a-lock)), the refusal ends *nothing was moved or declared*. A `mv` killed after the rename and before the declaration leaves `active.lock`. `prikk unlock` lists it, and `prikk unlock --lock <path>` clears it once you have confirmed that the process is gone. Then run the same `mv` again: it declares the move without touching the file. Committing instead records a deletion and a creation.

### Reviewing a live declaration before committing

A declaration you made and forgot becomes permanent history at the next commit. `prikk worktree-status` shows every live declaration:

```text
live rename declarations: 1
  old-name.txt -> new-name.txt [rename]
refused declarations: 0
```

Each line says what the next commit will do with that declaration, by the classifier `commit` itself obeys: `rename`, `deletion`, `deletion-ignored`, `never-tracked`, or `refused` with the message `commit` would give. A `rename` also says when content or mode changes beside it, as `[rename] (content also changes)`. The resolutions, and the JSON fields that carry them: [What the next commit would refuse](../reference/commands/record.md#what-the-next-commit-would-refuse).

### What a commit does with a live declaration

`prikk commit` checks every live declaration against the worktree at commit time:

- **Confirmed** (old path absent, new path present): it authors a `rename-path`, with any content or mode change on the same node in the same patch.
- **Nets to deletion:** the declared destination is not a file at commit time (it was deleted or replaced by a directory), or `.prikkignore` excludes it. The declaration is dropped and a plain deletion is authored, never a rename to nowhere.
- **Never tracked:** the declared source was never a sealed node (an untracked file moved with `prikk mv` before its first commit). There is no node to rename, so `commit` authors a creation at the destination.
- **Contradicted:** the worktree disagrees with the declaration. The whole commit is refused, naming it. Nothing is dropped silently.

A destination that is a symlink, FIFO or socket still resolves `rename`, and `commit` refuses over that path as it does for any such entry ([`worktree-status`](../reference/commands/record.md#what-the-next-commit-would-refuse) never opens it).

The refusal for a contradicted declaration names the way out for the state the worktree is in:

- **The source is back and the destination is gone** (a shell `mv` undid the move): `prikk mv <new> <old>` nets the declaration to no move and drops it, or `prikk mv <old> <new>` makes the move again. Repeating the shell `mv` is the one thing that does not help.
- **Both paths exist:** `prikk mv` itself refuses while both are there. Set one copy aside first: delete the old path and commit to author the rename, or delete the new path and run `prikk mv <new> <old>` to drop the declaration.
- **The destination is another tracked node** that this commit does not also move: `prikk mv <new> <old>` drops the declaration. The old path keeps its content and the destination stays deleted in the worktree, so the commit authors that deletion.

Each of these outcomes is correct, but none is silent: `prikk commit` names each declaration that did not become the rename it asserted, one line each, after the operations it authors. The reason is `destination is gone`, `destination is a directory` or `destination is ignored`, or, for a source that was never tracked, `source was never a tracked node; there was no node to rename`:

```text
$ prikk mv a.txt build/a.txt        # build/ is excluded by .prikkignore
moved a.txt -> build/a.txt
note: this declaration is authored into the next `prikk commit`; see `prikk worktree-status` to review it first
$ prikk commit -m moved
…
  delete-file a.txt
  declaration a.txt -> build/a.txt: destination is ignored; recorded as a deletion, not a rename
```

Moving a node more than once before a commit collapses to the net move: `prikk mv a b` followed by `prikk mv b c` authors one `rename-path`, `a -> c`. A declaration that returns to its starting point is dropped, and `prikk mv` says so at once, not at the next commit:

```text
$ prikk mv a.txt b.txt
moved a.txt -> b.txt
note: this declaration is authored into the next `prikk commit`; see `prikk worktree-status` to review it first
$ prikk mv b.txt a.txt
moved b.txt -> a.txt
declaration a.txt -> b.txt -> a.txt: nets to no move, dropped
```

Two nodes can be swapped in one commit by chaining declarations through a temporary name:

```sh
prikk mv a.txt tmp.txt
prikk mv b.txt a.txt
prikk mv tmp.txt b.txt
prikk commit -m "swap a.txt and b.txt"
```

### The commit-time hint — a suggestion about what you *didn't* declare

If you move a file with a plain shell `mv` and never tell prikk, `commit` sees an ordinary delete and an ordinary create. It may print a hint:

```text
$ mv old-name.txt new-name.txt      # a shell mv, not prikk mv -- never declared
$ prikk commit -m moved
…
  delete-file old-name.txt
  create-file new-name.txt
hint: looks like old-name.txt moved to new-name.txt; `prikk mv` would have preserved its identity
```

A disclosure line and a hint look different on purpose. A disclosure is indented like the operations above it, in the past tense, and says what did happen to something you declared. A hint is not indented, is conditional (*would have*), and says what might have been true of something you never declared. **The hint authors nothing**: it is a line of output, never a fact in history. It never prompts or blocks, and no flag makes it a default. The signal is exact content equality, never similarity.

- **A declared move never triggers it.** There is nothing left to suggest.
- **An ambiguous set prints no hint.** Two deleted and two created files with identical content: which moved to which cannot be known.
- **A mass reorganisation prints one summary line**, not a wall of hints, once a commit's unambiguous candidates pass a small threshold: *hint: 12 deleted/created pairs in this commit look like moves; `prikk mv` would have preserved their identity*.

### What this does not do

- No conflict witness for two declarations naming the same destination.
- Symlink renaming is out of scope, the same as symlink authoring.

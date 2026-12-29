# Recording Your Work

`prikk commit` authors the current worktree into a node-addressed patch and appends it to the active
WAL. The patch carries a real role-bound Ed25519 `AUTHOR` signature.

```sh
# `prikk setup` wrote your AUTHOR seed to the key directory (~/.config/prikk/author.seed), where
# commit looks for it: nothing to export. To sign with another seed instead, name it:
#   export PRIKK_AUTHOR_SEED_FILE="<path to a 0600 seed file>"
#   export PRIKK_AUTHOR_KEY_ID="<an id>"           # optional: overrides the key-id file beside the seed

prikk commit -m "record changes"
# --text-edits is accepted for compatibility; text nodes author EditText either way:
prikk commit --text-edits -m "record text changes"
# Explicit unborn local branch genesis:
prikk commit --ref heads/topic -m "start topic"
```

`--from-worktree` is accepted and changes nothing: authoring from the worktree is the only behavior.

## Taking back your newest commit

`prikk commit` queues a patch; until `prikk seal` seals the queue, you can take back the newest one:

```sh
prikk status --format json        # lists the queued commits, with their patch ids
prikk uncommit <patch-id> --plan-only
prikk uncommit <patch-id>
```

Nothing is wrong when you do this. The patch leaves the queue (and is kept in the recovery log), the files in your worktree are
not changed, and the next `prikk commit` includes them. Sealed history is never touched; to undo a sealed change, use
[`prikk rollback-draft`](undoing.md#undoing-sealed-work). Only the newest queued commit can be taken back: if others were queued
after the one you mean, take those back first (committing a change again gives it a new patch id only where the patch is new: the id covers the operations, the purpose and the message). `--plan-only` says what will
happen, including what the next `commit` does about each operation, and a run prints the same. If it is interrupted, type the
same command again. To undo it: `prikk doctor --recovery-restore <run>` (the run id is printed), which refuses once anything has
changed since.

Taking a commit back also clears the refusal `sync seal --claim` gives while a commit is queued. The files stay in your
worktree, and `sync seal` onto the current branch refuses a file of yours that sits where one of the claim's files goes (it names
the file, and nothing is written): move that one aside first. Your other files are left alone.

## Baseline

Authoring compares the worktree against a baseline node lifecycle state:

- **Published ref:** the baseline is reconstructed from authoritative node-addressed replay of the
  `heads/main` (or `--ref`) lineage — never from a snapshot manifest.
- **Genesis (fresh local branch):** when a valid `heads/*` target ref has never been published, the first commit
  authors against an empty baseline, so every worktree file becomes a `CreateFile`. The following
  `seal --ref heads/<branch>` publishes the first block as a Root block.

`commit --ref heads/topic` on an unborn ref, in a worktree no branch with history has written (a fresh
repository), creates an independent Root history from the current worktree. It does not copy/fork
`heads/main`, switch the checkout branch, or create a merge base. A later `prikk branch switch heads/topic`
brings the current-branch pointer in line with what the worktree already holds.

In a worktree last written from a branch with history, `commit --ref` onto an unborn ref refuses
(``refusing to commit: heads/topic is now at an unpublished (unborn) state, and this worktree was last
written from Block …``). It names ``heads/topic does not exist; run `prikk branch create heads/topic` first,
then `prikk branch switch heads/topic` `` (with `--from heads/<name>` when the current branch has no published
history, as the switch's own refusal says). `branch create` starts the new branch at another branch's tip, not a
Root of its own; for a Root of its own, the refusal names a repository of its own (`prikk setup <new-dir>`).

## Commands that move the current branch

Five commands can move the branch your worktree is on, and each writes the result into the worktree
itself, so the worktree and the branch end in step and the next `prikk commit` finds nothing stale:

- `merge --into <the current branch>`;
- `branch create --from <ref>`, when the new branch is the unborn current branch;
- `sync seal <ref> --claim <id>` (or `--claims <file>`) onto the current branch;
- `archive import --adopt` and `bundle import --adopt`, for a ref that becomes the current branch.

Each one checks two things before it writes anything, and refuses if either fails:

- **The worktree is clean against its own recorded baseline.** A worktree with uncommitted changes
  refuses the command, naming the paths `prikk worktree-status` lists. Commit them or restore them,
  then run the command again.
- **No file is in the way.** A file that is not tracked, sitting at a path the new tip's files
  occupy, refuses the command: `<n> file(s) are in the way of <ref>'s files: <path> (…); move them
  aside before <action> (nothing was written)`. Move the file aside and run the command again.

A command that refuses leaves `.prikk` and the worktree as it found them (apart from `.prikk`'s own
cache), so nothing needs undoing. `archive import --adopt` and `bundle import --adopt` make both checks
before they admit anything.

For `sync seal` with several claims, claims seal in order and sealing stops at the first claim that
fails, keeping the seals before it; the worktree is then written to match what actually sealed, and
then the error is reported. A batch that seals nothing writes nothing into the worktree. If an
`archive import` is interrupted after a ref is adopted but before its files are written, running the
same import again finishes the write and reports the ref as adopted, completed by the earlier run;
no `branch switch` is needed.

If a file appears in the way after the branch has moved (created by a process outside prikk),
the error says the branch was published, names the file, and says to move it aside and run
`prikk branch switch <the current branch>`, which finishes the write.

A command that moves a branch which is *not* the current one leaves the worktree alone.
`rollback-draft --append-inverse` also leaves the worktree alone, and says so: `prikk seal`, then
`prikk branch switch <ref>`, applies the inverse. See [Command Surface](../reference/commands.md)
for the exact messages.

The active WAL queues commits until `seal`, up to the queue limit described in the [FAQ](faq.md). The
active WAL records the one ref it belongs to, and a commit for a different ref is refused while the queue is
non-empty, so `seal --ref heads/main` cannot publish a patch authored for `heads/topic`
(`active_ref_ownership` in `crates/prikk-store/src/commit_boundary/active.rs`).

## Operation mapping

Existing-node kind is authoritative:

- new file → `CreateFile` (fresh CSPRNG-minted `node_id`, normalized mode)
- removed tracked file → `DeleteNode`
- modified text file → deterministic arbitrary-span `EditText`
- modified binary file → `ReplaceBinary`
- permission-only change → `ChangePerm`

The operation that removes a file is **`DeleteNode`**: it is the word `checkout --patch-plan` prints, and `delete-node` is the spelling in `--format json`. The lines `prikk commit` and `inverse-plan` print for it say `delete-file`: they are the same operation.

Path handling is strict: non-UTF-8 worktree paths fail closed, and traversal/reserved-name/collision
rules apply as elsewhere. For the exact repository path and worktree scanner boundary, see
[path and worktree safety](../reference/path-safety.md). A path matched by a `.prikkignore` rule
at the repository root is skipped by this scan entirely — never authored, never reported — see
[Ignoring Worktree Paths](ignore.md).

## What `commit` does not do

- symlink authoring (fails closed on all symlinks)
- text↔binary kind transitions: a text node whose new bytes are not valid UTF-8 fails closed (the commit is refused); a binary
  node stays a binary node and authors `ReplaceBinary`, even when its new bytes read as text
- rename detection: a move not declared with [`prikk mv`](recording.md#declared-move-and-rename-authoring) is a `DeleteNode` + `CreateFile`
  (with a `hint:` line when the content is identical)
- per-ref active WALs: the queue belongs to one ref at a time
- splitting one text change into several edits (a commit records one text operation per file, from the first changed byte to the last). When both sides of a merge edit the same file, the merge refuses (`Deferred`, or `Conflict` where the edits touch the same line)

Signature scope: worktree commits are role-bound Ed25519 `AUTHOR`-signed. This does not imply
trust-store enforcement, key management, `MAINTAINER`/publication signing, rollback authorization, or
publication-grade repository trust.

## Content-Anchored Text Edits

Prikk generates and replays deterministic arbitrary-span `EditText` for existing text-file nodes. A modified text file is represented as one enclosing span selected by byte LCP/LCS and widened
to UTF-8 character boundaries. The record remains the FDD-03 node-addressed, span-anchored `EditText`
shape; no offsets or new identity fields are added.

A plain `prikk commit` authors text edits from worktree changes:

```sh
prikk commit -m "record text changes"
```

`--text-edits` and `--from-worktree` are accepted and change nothing: the kind of the existing node decides, so a change to a
text file authors `EditText` and a change to a binary file authors `ReplaceBinary`.

Generation and replay remain conservative:

- Only modified tracked files are candidates.
- Both baseline and current bytes must be valid UTF-8.
- Text edits use a single deterministic enclosing span; a change is never split into several smaller edits.
- Byte-level differences that split a multibyte character are widened to the enclosing UTF-8 character.
- A text node whose new bytes are not valid UTF-8 fails closed: the commit is refused, and the change does not become a `ReplaceBinary`. A binary node stays a binary node ([what `commit` does not do](recording.md#what-commit-does-not-do)).
- Replay localizes by `old_span_text`, left/right anchor hashes, and `span_id`, then splices exactly.

This deliberately avoids byte offsets and line offsets: no offset is part of patch identity or a replay
precondition.

Current validation rules:

- `old_span_hash` is exactly 32 bytes.
- `old_span_hash` must equal `text_span_hash(old_span_text)`.
- `old_span_text` and `replacement_text` must be well-formed UTF-8.
- The target `node_id` must name a live `TextFile` during replay.

An edit's inverse is planned by [`inverse-plan`](../reference/commands/undo.md#inverse-plan). Splitting one change into several
edits is not done (see [worktree patch authoring](recording.md#recording-your-work)), and **when both sides of a merge edit the same file, the merge refuses** (`Deferred`, or `Conflict` where the edits touch the same line;
[Patch Algebra](../reference/patch-algebra.md#evidence-outcomes)).

## Declared Move and Rename Authoring

`prikk mv <old> <new>` is how prikk authors a `RenamePath` operation. Renames are
never inferred from content — comparing bytes to guess "this looks like that file, renamed" is not
something prikk does. A rename only ever comes from an explicit declaration.

```sh
prikk mv old-name.txt new-name.txt
```

This both performs the move on disk and records a declaration. The declaration is durable, kept
alongside the active queue, and is authored into the *next* `prikk commit` — not immediately.

### The four worktree states

`prikk mv` keys its behavior on existence only, never on content:

| Worktree state | Behavior |
|---|---|
| `<old>` exists, `<new>` does not | Perform the rename, record the declaration |
| `<old>` is gone, `<new>` exists | Record the declaration only — no bytes are touched |
| Both exist | Refused — two files exist, and which one is the tracked node is not prikk's to guess |
| Neither exists | Refused — there is nothing to move |

The second row is what makes the command useful for the ordinary flow of running a shell `mv` and
only afterward remembering to tell prikk about it:

```text
$ mv old-name.txt new-name.txt         # already moved by hand
$ prikk mv old-name.txt new-name.txt   # records the declaration; touches no bytes
declared old-name.txt -> new-name.txt (already moved on disk; no bytes touched)
note: this declaration is authored into the next `prikk commit`; see `prikk worktree-status` to review it first
```

Where the command moves the file itself, its first line is `moved <old> -> <new>`.

### Beside another command

`mv` takes the active lock before it looks at either path and holds it until the move is declared,
so a `commit` running at the same moment sees the move and its declaration together or
neither. If the lock stays held past the wait (5 seconds, `PRIKK_LOCK_WAIT_SECONDS`), the refusal ends
``nothing was moved or declared``. A `mv` killed after the rename and before the declaration leaves
`active.lock`; `prikk unlock` lists it, and `prikk unlock --lock <path>` clears it once you have confirmed that process is gone. Then run
the same `mv` again, which declares the move without touching the file. Committing instead records a deletion and a creation.

### Reviewing a live declaration before committing

A declaration made and forgotten becomes permanent history at the next commit. `prikk worktree-status`
shows every live declaration, in prose and in `--format json`:

```sh
prikk worktree-status
```

```text
live rename declarations: 1
  old-name.txt -> new-name.txt [rename]
refused declarations: 0
```

**Each line says what the next commit will do with that declaration**, from the same classifier
`commit` obeys — `rename`, `deletion`, `deletion-ignored`, `never-tracked`, or `refused` with
commit's own message. A `rename` also says when content or mode changes alongside it
(`[rename] (content also changes)`), because `commit` authors those in the same patch. In
`--format json` the fields are `resolution`, `refusal`, `content_changed` and `mode_changed`, plus a
top-level `refused_declaration_count`. See
[Worktree Status](../reference/commands/record.md#worktree-status).

### What a commit does with a live declaration

`prikk commit` consumes every live declaration against the worktree at commit time:

- **Confirmed** (old path absent, new path present): authors a `RenamePath`. Any simultaneous content
  or mode change on the same node is authored alongside it in the same patch.
- **Nets to deletion**: if the declared destination is no longer a file at commit time — deleted,
  **replaced by a directory**, or excluded by `.prikkignore` — the declaration is dropped and a plain
  deletion is authored instead, never a rename to nowhere. The disclosure names which:
  `destination is gone`, `destination is a directory`, or `destination is ignored`. A directory is only
  ever reported as ignored when `.prikkignore` really excludes it.
- **Not a regular file**: a symlink, FIFO or socket at the destination still resolves `rename` — and
  `commit` refuses over that path, as it does for any such entry in the worktree. `worktree-status`
  never opens it, so `content_changed` and `mode_changed` are `null` for it.
- **Never tracked**: if the declared source was never a sealed node (an untracked file, moved with
  `prikk mv` before its first commit), there is no node to rename: `commit` authors a creation at the destination and says
  `source was never a tracked node; there was no node to rename`.
- **Contradicted**: if the worktree disagrees with the declaration (the source path is back on disk),
  the whole commit is refused, naming the declaration. Nothing is silently dropped. The refusal names
  the way out for the state the worktree is actually in, and every route it names was measured:
  - **the source is back and the destination is gone** (a shell `mv` undid the move):
    `prikk mv <new> <old>` nets the declaration to no move and drops it, or `prikk mv <old> <new>`
    makes the move again. Undoing it with a *shell* `mv` is what produced this state, so repeating
    that is the one thing that does not help.
  - **both paths exist**: `prikk mv` itself refuses while both are there, so set one copy aside
    first — delete the old path and commit to author the rename, or delete the new path and then run
    `prikk mv <new> <old>` to drop the declaration.
  - **the destination is another tracked node** this commit does not also move: `prikk mv <new>
    <old>` drops the declaration; the old path keeps its content and the destination stays deleted in
    the worktree, so the commit authors that deletion.

Every one of these outcomes is correct on its own — a deletion really is the honest record for a file
moved into an ignored directory, for instance. What would be wrong is doing this silently: a user who
asserted a move deserves to see what actually happened to it. So `prikk commit` names every declaration
that did not become the rename it asserted, one line each, alongside the operations it authors:

```text
$ prikk mv a.txt build/a.txt        # build/ is excluded by .prikkignore
moved a.txt -> build/a.txt
note: this declaration is authored into the next `prikk commit`; see `prikk worktree-status` to review it first
$ prikk commit -m moved
…
  delete-file a.txt
  declaration a.txt -> build/a.txt: destination is ignored; recorded as a deletion, not a rename
```

Renaming a node more than once before a commit collapses to the net move: `prikk mv a b` followed by
`prikk mv b c` authors exactly one `RenamePath`, `a -> c` — never two hops. A declaration that returns
to its starting point (`prikk mv a b` then `prikk mv b a`) is dropped entirely; nothing is authored —
and `prikk mv` says so immediately, since the round trip is resolved right there, not at the next
commit:

```text
$ prikk mv a.txt b.txt
moved a.txt -> b.txt
note: this declaration is authored into the next `prikk commit`; see `prikk worktree-status` to review it first
$ prikk mv b.txt a.txt
moved b.txt -> a.txt
declaration a.txt -> b.txt -> a.txt: nets to no move, dropped
```

### The commit-time hint — a suggestion about what you *didn't* declare

If you move a file with a plain shell `mv` and never tell prikk, `commit` sees an ordinary delete
and an ordinary create — nothing tells you identity could have been preserved. `commit` may print a
hint for that:

```text
$ mv old-name.txt new-name.txt      # a shell mv, not prikk mv -- never declared
$ prikk commit -m moved
…
  delete-file old-name.txt
  create-file new-name.txt
hint: looks like old-name.txt moved to new-name.txt; `prikk mv` would have preserved its identity
```

**The hint and a disclosure line look deliberately different, on purpose**, because they mean
opposite things — one is a fact about something you asserted, the other is a guess about something
you didn't:

```text
  declaration a.txt -> build/a.txt: destination is ignored; recorded as a deletion, not a rename
hint: looks like old-name.txt moved to new-name.txt; `prikk mv` would have preserved its identity
```

A disclosure line is indented like the operations above it, past tense, and says what *did* happen
to something you declared. A hint is unindented, conditional ("would have"), and says what *might*
have been true of something you never declared at all — the same shape as this guide's own "note:"
lines, not the operation list.

**The hint authors nothing.** It costs a line of output, never a fact in history, which is exactly
why it is allowed to be wrong. It never prompts and never blocks, and there is no flag to make it a
default — the machine suggests, you assert, always with `prikk mv` itself.

The signal is exact content equality only — never similarity scoring, and never anything cleverer.
A few cases the signal alone would get wrong are handled directly:

- **A declared move never triggers it.** `prikk mv` already authored a `RenamePath`; there is
  nothing left to suggest.
- **An ambiguous set prints no hint.** Two deleted files and two created files sharing identical
  content — which moved to which is unknowable, and a wrong guess is worse than silence.
- **A mass reorganisation prints one summary line**, not a wall of hints, once a commit's own
  unambiguous candidates pass a small threshold.

Two nodes can be swapped in one commit by chaining declarations through a temporary name:

```sh
prikk mv a.txt tmp.txt
prikk mv b.txt a.txt
prikk mv tmp.txt b.txt
prikk commit --from-worktree -m "swap a.txt and b.txt"
```

### What this does not do

- No similarity scoring in the commit-time hint above — exact content equality only, and nothing
  cleverer.
- No conflict witness for two declarations naming the same destination.
- Symlink renaming is out of scope, the same as symlink authoring generally.

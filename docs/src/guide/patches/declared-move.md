# Declared Move and Rename Authoring

`prikk mv <old> <new>` is how prikk authors a `RenamePath` operation. Renames are
never inferred from content — comparing bytes to guess "this looks like that file, renamed" is not
something prikk does. A rename only ever comes from an explicit declaration.

```sh
prikk mv old-name.txt new-name.txt
```

This both performs the move on disk and records a declaration. The declaration is durable, kept
alongside the active queue, and is authored into the *next* `prikk commit` — not immediately.

## The four worktree states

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

## Beside another command

`mv` takes the active lock before it looks at either path and holds it until the move is declared,
so a `commit` running at the same moment sees the move and its declaration together or
neither. If the lock stays held past the wait (5 seconds, `PRIKK_LOCK_WAIT_SECONDS`), the refusal ends
``nothing was moved or declared``. A `mv` killed after the rename and before the declaration leaves
`active.lock`; `prikk unlock` lists it, and `prikk unlock --lock <path>` clears it once you have confirmed that process is gone. Then run
the same `mv` again, which declares the move without touching the file. Committing instead records a deletion and a creation.

## Reviewing a live declaration before committing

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
[Worktree Status](../../reference/commands/record.md#worktree-status).

## What a commit does with a live declaration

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

## The commit-time hint — a suggestion about what you *didn't* declare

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

## What this does not do

- No similarity scoring in the commit-time hint above — exact content equality only, and nothing
  cleverer.
- No conflict witness for two declarations naming the same destination.
- Symlink renaming is out of scope, the same as symlink authoring generally.

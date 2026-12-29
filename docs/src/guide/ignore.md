# Ignoring Files

`.prikkignore` is a plain file at the repository root. Each non-blank line is one rule: a literal repository-relative path prefix.

```
target
build/output
```

`target` matches `target` itself and everything under `target/`, never `target2` or `targetfoo`. Matching is by whole path component, not by string prefix, so a rule cannot cover a differently named sibling. A trailing `/` is allowed and ignored.

## What the syntax deliberately does not have

There is no globbing, no negation, no comment line and no per-directory file. `*.log` is the literal name of one file, not a pattern, and a line that starts with `#` is a path too. This is a stated limit, not a first step toward gitignore compatibility: a syntax that nearly matches gitignore would be worse than one that plainly does not.

## Where it binds

`.prikkignore` is consulted where prikk reads the worktree to decide what to author or show:

- [`prikk commit`](recording.md#recording-your-work)'s walk of the worktree;
- the untracked-path scan of [`prikk worktree-status`](../reference/commands/record.md#worktree-status);
- the worktree side of [`prikk diff`](../reference/commands/read.md#diff), which reads the worktree as `commit` does;
- the destination of a declared move. A destination that a rule matches resolves as `deletion-ignored` ([Declared Move and Rename Authoring](recording.md#declared-move-and-rename-authoring)).

A path a rule matches is never discovered, so it is never authored and never reported.

**Nowhere else.** Applying a patch, replaying history, verifying a repository and materializing a checkout ignore `.prikkignore` entirely. If they used it, two repositories holding the same signed history but different `.prikkignore` files could disagree about what that history means. The file governs what is proposed for authoring, never what sealed history is.

**A rule never hides an already-tracked path**, or a path under one. A line added to `.prikkignore` cannot make `commit` read an existing file as missing and author a deletion for it. Only untracked paths are affected.

An ignored directory is skipped without being opened. That matters beyond speed: `commit`'s walk refuses a symlink or an unsupported entry, and a directory such as `node_modules/` is full of them. Ignoring the directory is what lets such a worktree commit.

## A malformed file refuses; an absent one does not

A `.prikkignore` that is not valid UTF-8, or has a line that is not a valid repository-relative path once a trailing `/` is stripped, is refused by `commit` and by `worktree-status`. Neither treats it as empty:

```text
error: invalid name: .prikkignore is not valid UTF-8
error: invalid name: .prikkignore line 1: invalid name: absolute paths are not allowed
```

The second line names the first bad line and the reason, such as `absolute paths are not allowed` or `dot path components are not allowed`. No `.prikkignore` at all means no rules.

## It is an ordinary tracked file, not configuration

`.prikkignore` is committed and signed like any other worktree file, and it travels through `bundle export` and `bundle import` and through `sync` the same way. `prikk config` has nothing to do with it. A repository you receive carries the sender's rules, and they shape your future commits. They change nothing in the patches you already received.

## Limits

A file swept into history by mistake stays in history. A later `commit` can delete it, but the history keeps it. `.prikkignore` prevents future capture only.

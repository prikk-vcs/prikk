# FAQ

The conceptual questions the [Tutorial](tutorial.md) raises but does not stop to answer, and the
ones that decide whether a first repository becomes a second one.

## What do I run first?

`prikk setup ./my-repo`: it makes the repository, your two keys and the trust step in one command
(see [First Run](first-run.md)). Inside it, `prikk commit -m "<message>"` and `prikk seal --allow-no-audit`
follow.

The [Tutorial](tutorial.md) does the same one command at a time. It starts with `prikk init`, so that
you meet each refusal a missing key causes and what it means. It is the path from an empty directory to
a sealed, verified repository, and an automated test runs it, so it will not silently go stale.

## What is sealing, and do I have to do it?

**Yes, if you want the commit to count as history.** `commit` only appends a signed Patch to a local,
per-session write-ahead log — nothing is published yet, and nothing else can see it. `seal` is the
step that turns everything queued in that log into a signed `Block`, publishes a `RefState` pointing
at it, and makes it part of the ref's real history. You can commit many times before sealing (they
queue), but until you seal, there is no history to check out, verify against, or share — only a
pending queue `status` can show you.

There is no auto-seal. A workflow that only commits and never seals is a workflow that never
publishes anything.

## How many commits can I queue before sealing?

Two environment variables bound the queue, both fail-closed on a malformed value:

- `PRIKK_ACTIVE_PATCH_WARN` — warn at this many queued patches (default 800)
- `PRIKK_ACTIVE_PATCH_LIMIT` — refuse further commits at this many (default 1000)

The warn value must not exceed the limit: a pair that breaks this refuses `commit`, and `status` while
patches are queued (`error: PRIKK_ACTIVE_PATCH_WARN (800) must not exceed PRIKK_ACTIVE_PATCH_LIMIT
(700)`). To set a limit below 800, lower the warn value as well.

The limit is checked before any write, so a refused commit leaves no partial state. Committing and
sealing one-for-one works too; nothing forces accumulation.

## Why does this need keys at all?

Every commit and every seal in Prikk is a **signed** object, not a plain record — there is no
unsigned mode. Two different roles sign two different things:

- **Author** — signs the Patch a `commit` produces. Identifies who authored a change.
- **Maintainer** — signs the `Block`/`RefState` a `seal` produces, and must be a key the
  repository has been told to trust first (`trust maintainer add`). Identifies who published it.

Prikk keeps these separate even for a single-person repository, because the two signatures answer
different questions later: *who wrote this content* and *who decided it should become history*. See
[Trust and Threat Model](../reference/trust-threat-model.md) for what each signature is actually
checked against, and [Security and Signing Setup](security-setup.md) for how key material is
supplied — a seed file per role, not a keychain.

## Why is it `heads/topic` and not `topic`?

Every ref name is fully qualified: branches are `heads/<name>`, tags are `tags/<name>`. A bare name
is refused:

```
error: invalid name: ref topic is not a local branch ref; expected heads/<name>
```

The qualification exists so a ref's *kind* is legible from its own name, without needing to look
anywhere else to know whether `v1` names a branch or a tag. There is no default or implicit
prefix — every command that names a ref (`branch create`, `tag create`, `--ref`) takes the qualified
form.

## How do I switch branches?

```sh
prikk branch switch heads/<name>
```

`.prikk/current-branch` names the current branch (`heads/main` in a new repository), and every
command that takes `--ref` defaults to it. `branch switch` changes the worktree to the other branch's
files and then moves the pointer. It refuses, and writes nothing, when the branch does not exist or is
closed, when unsealed work belongs to another branch (`seal` first), or when the worktree has changes
against the branch you are on (`prikk worktree-status` lists them). Untracked files are never
touched; a file of the old branch is deleted only when it is unchanged. Switching to the branch you
are already on is a no-op when the worktree already matches it — including when the branch has never
been sealed, which just says so rather than claiming the branch does not exist. When the worktree has
fallen behind the branch (`prikk worktree-status` says `behind heads/<name>`), switching to it brings
the files up to date.
If `.prikk/current-branch` cannot be read (it is empty, or names a branch that does not exist) in a repository with nothing sealed yet, `prikk branch switch heads/main` writes it, and `prikk commit` works after.

An explicit `--ref` still works on every command without switching. `prikk branch list` shows what
exists and marks the current branch with `*`. **A fresh repository's current branch, before its first
`seal`, is not one of those rows** — it has no published history to list — but is still named: prose
prints one line below `no branches` (``current branch heads/main has no published history yet; the
first `prikk seal` publishes it``), and `--format json` carries it as a top-level
`"unpublished_current_branch"` field, `null` once it has been sealed.

## Is my data safe in a Prikk repository right now?

Prikk is early implementation software and is not a production Git replacement. Nothing in this
tutorial, FAQ, or troubleshooting page is a claim otherwise — work through them with content you can
afford to lose, and see [Platform Support](../reference/platform-support.md) and
[Non-Goals](../reference/non-goals.md) for what is and is not currently guaranteed.

## Something else?

If a real refusal sent you here and this page does not answer it, check
[Troubleshooting](troubleshooting.md) first — it is organized by the exact message you saw, not by
concept.

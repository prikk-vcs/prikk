# FAQ

The conceptual questions the [Tutorial](tutorial.md) raises but does not stop to answer, and the ones that decide whether a first repository becomes a second one.

## What do I run first?

`prikk setup ./my-repo` makes the repository, your two keys and the trust step in one command ([First Run](first-run.md)). Inside it, `prikk commit -m "<message>"` and `prikk seal --allow-no-audit` follow.

The [Tutorial](tutorial.md) does the same one command at a time. It starts with `prikk init`, so that you meet each refusal a missing key causes and what it means.

## What is sealing, and do I have to do it?

**Yes, if you want the commit to count as history.** `commit` signs a patch and appends it to a local queue, the active WAL. Nothing is published and nothing else can see it. `seal` turns everything queued into one signed block, publishes a `RefState` that points at it, and makes it part of the branch's history. You can commit many times before you seal. Until you seal there is no history to check out, verify or share; `prikk status` shows the queue.

There is no auto-seal. A workflow that only commits never publishes anything.

## How many commits can I queue before sealing?

Two environment variables bound the queue. Each refuses a malformed value:

- `PRIKK_ACTIVE_PATCH_WARN`: warn at this many queued patches (default 800).
- `PRIKK_ACTIVE_PATCH_LIMIT`: refuse further commits at this many (default 1000).

The warn value must not exceed the limit. A pair that breaks this refuses `commit`, and `status` while patches are queued:

```text
error: PRIKK_ACTIVE_PATCH_WARN (800) must not exceed PRIKK_ACTIVE_PATCH_LIMIT (700)
```

To set a limit below 800, lower the warn value as well. A value that is not a positive integer is refused too. The limit is checked before any write, so a refused commit leaves no partial state. Committing and sealing one for one works too.

## Why does this need keys at all?

Every commit and every seal is a **signed** object. There is no unsigned mode. Two roles sign two different things:

- **Author** signs the patch a `commit` produces. It says who authored a change.
- **Maintainer** signs the block and `RefState` a `seal` produces, and must be a key the repository has been told to trust first (`trust maintainer add`). It says who published it.

The two signatures answer different questions later: who wrote this content, and who decided it should become history. So they stay separate even in a repository of one person. What each signature is checked against: [Trust and Threat Model](../reference/trust-threat-model.md). How key material is supplied (a seed file per role, not a keychain): [Security and Signing Setup](security-setup.md).

## Why is it `heads/topic` and not `topic`?

Every ref name is fully qualified: branches are `heads/<name>`, tags are `tags/<name>`. A bare name is refused:

```text
$ prikk branch create topic
error: invalid name: ref topic is not a local branch ref; expected heads/<name>
```

The qualification makes a ref's kind legible from its own name: you do not have to look anywhere else to know whether `v1` names a branch or a tag. There is no default or implicit prefix. Every command that names a ref (`branch create`, `tag create`, `--ref`) takes the qualified form.

## How do I switch branches?

```sh
prikk branch switch heads/<name>
```

`.prikk/current-branch` names the current branch (`heads/main` in a new repository), and every command that takes `--ref` defaults to it. `branch switch` changes the worktree to the other branch's files, then moves the pointer.

It refuses, and writes nothing, when the branch does not exist or is closed, when unsealed work belongs to another branch (`seal` first), or when the worktree has changes against the branch you are on (`prikk worktree-status` lists them). Untracked files are never touched, and a file of the old branch is deleted only when it is unchanged. Switching to the branch you are on does nothing when the worktree already matches it; when the worktree has fallen behind the branch (`worktree-status` says `behind heads/<name>`), it brings the files up to date. Every refusal: [`branch`](../reference/commands/branches.md#what-branch-refuses) and [Switching branches](../reference/commands/record.md#switching-branches). If `.prikk/current-branch` cannot be read, see [the entry in Troubleshooting](troubleshooting.md#error-precondition-not-met-prikkcurrent-branch-names-ref-which-does-not-exist-).

An explicit `--ref` works on every command without switching. `prikk branch list` shows what exists and marks the current branch with `*`. **A fresh repository's current branch is not one of those rows before its first `seal`**, because it has no published history, but it is still named:

```text
no branches
current branch heads/main has no published history yet; the first `prikk seal` publishes it
```

`--format json` carries it as `unpublished_current_branch`, `null` once the branch has been sealed ([fields](../reference/json.md#branch-list-v1)).

## Is my data safe in a prikk repository?

prikk is early implementation software and is not a production Git replacement. Work through the tutorial, this FAQ and the troubleshooting page with content you can afford to lose. [Platform Support](../reference/platform-support.md) and [Non-Goals](../reference/non-goals.md) say what is and is not guaranteed.

## Something else?

If a real refusal sent you here and this page does not answer it, look in [Troubleshooting](troubleshooting.md) first. It is organized by the exact message you saw, not by concept.

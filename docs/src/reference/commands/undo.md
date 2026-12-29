# Commands: Undo sealed work

## `inverse-plan`

```sh
prikk inverse-plan [path] [--ref REF]
```

`inverse-plan` shows the patch that would undo the whole history of a ref, and writes nothing. [`rollback-preview`](#rollback-preview) and [`rollback-draft`](#rollback-draft) read the same plan.

### What `inverse-plan` does

It walks the chain of sealed blocks (one parent each) from the first block to the tip of the ref, the same chain replay uses, and derives an unsigned inverse patch, last operation first. It writes no object and no record. The patch id it prints is only a hint for the unsigned patch: no object has that id.

These are the operations it inverts. Each inverse operation is printed under the name in the second column.

| a file was | its inverse |
|---|---|
| created | `delete-file` |
| deleted | `create-file` |
| edited as text | `edit-text` |
| replaced as a binary file | `replace-binary` (old and new content swapped) |
| given another mode | `change-perm` (old and new mode swapped) |

`--ref` takes any published ref, not only a branch. A tag resolves through its tag object to the block it names, so `--ref tags/v1` plans the inverse of the chain up to the tagged block, which need not be the branch tip. `rollback-preview` and `rollback-draft-verify` resolve a tag the same way. `rollback-draft` needs a branch.

A rename in the chain is not inverted (see below). Replay is not so limited: `checkout --patch-plan` and `checkout --patch-materialize` exit `0` on a chain that holds a rename. A symlink has no inverse either, and no ordinary history holds one: `commit` refuses to author a symlink.

What a rollback does not have, and where it is stated: [What a rollback does not have](../../guide/undoing.md#what-a-rollback-does-not-have).

### Options of `inverse-plan`

| option | meaning | default |
|---|---|---|
| `path` | the repository | the current directory |
| `--ref REF` | the ref to plan | the branch `.prikk/current-branch` names |

### What `inverse-plan` refuses

| the line says | exit | way out |
|---|---|---|
| `unsupported object type: the inverse of a RenamePath is not built` (a rename anywhere in the chain; `mv` authors renames) | `1` | Make the opposite change yourself (move the file back) and commit it. |
| `unsupported object type: the inverse of a CreateSymlink is not built` | `1` | None needed in ordinary use: nothing authors a symlink. |
| `precondition not met: ref <name> does not exist in this repository` | `1` | Name a published ref: `prikk branch list`. |
| `precondition not met: <ref> has nothing to invert: …` (the chain carries no operation to reverse) | `1` | None: there is nothing to undo. |
| `inverse-plan accepts at most one path`, a `--ref` with no value or an empty one, an unknown option (`--format` too: there is no JSON form) | `2` | Fix the call. |

A received ref (`remotes/…`) is refused as for every command that cannot use one: [A received ref](../commands.md#a-received-ref).

### Output of `inverse-plan`

```text
patch inverse plan repository: …
ref: heads/main
target block: 3de46a53f4c5011650f50b10a57ad395e27eb76a1a1d51ead9c95a8a460ac3ae
blocks inspected: 2
patches inspected: 2
original operations: 4
inverse operations: 4
unsigned inverse patch id hint: 462f83614174904bfe05c5bb3315a275204cef48ca32d92b25b100ed6d4ca2e0
  0001 edit-text a.txt
  0002 delete-file c.txt
  0003 delete-file b.dat
  0004 delete-file a.txt
note: this is a non-mutating unsigned inverse plan for the supported operation subset
```

Each numbered line is one inverse operation, in the order it applies.

## `rollback-preview`

```sh
prikk rollback-preview [path] [--ref REF]
```

`rollback-preview` shows, file by file, what a rollback of a ref would change, and writes nothing.

### What `rollback-preview` does

It makes two read-only checks: it derives the inverse plan ([`inverse-plan`](#inverse-plan)), and it replays the chain to the current state of the ref. It then compares that state with the empty state before the first block. A rollback reaches back to the chain's first block, and a checkpoint snapshot never moves that target. The target is always the empty state, so each file in the ref shows as `would-delete`.

It does not write objects, append to the queue, publish a ref or touch the worktree. To act on the preview, [`rollback-draft`](#rollback-draft) appends the inverse to the queue. `--ref` is as for `inverse-plan`, a tag included.

### Options of `rollback-preview`

| option | meaning | default |
|---|---|---|
| `path` | the repository | the current directory |
| `--ref REF` | the ref to preview | the branch `.prikk/current-branch` names |

### What `rollback-preview` refuses

It refuses what `inverse-plan` refuses, with the same words, exit codes and ways out: a rename in the chain, an unknown ref, a received ref, a call that is not well formed. There is no JSON form.

### Output of `rollback-preview`

```text
rollback preview repository: …
ref: heads/main
target block: 3de46a53f4c5011650f50b10a57ad395e27eb76a1a1d51ead9c95a8a460ac3ae
blocks validated: 2
patches validated: 2
inverse operations: 4
unsigned inverse patch id hint: 462f83614174904bfe05c5bb3315a275204cef48ca32d92b25b100ed6d4ca2e0
current files: 3
current content bytes: 16
preview files: 0
preview content bytes: 0
changes: 3
would create: 0
would delete: 3
would replace: 0
  would-delete a.txt current-bytes=8 preview-bytes=<absent>
  would-delete b.dat current-bytes=4 preview-bytes=<absent>
  would-delete c.txt current-bytes=4 preview-bytes=<absent>
note: this is a non-mutating rollback preview to the empty state before the chain
```

## `rollback-draft`

```sh
prikk rollback-draft --append-inverse [path] [--ref REF] -m|--message <message>
```

`rollback-draft` queues the inverse of a branch's history as one signed patch. The walk from draft to a changed worktree is in [Undoing Sealed Work](../../guide/undoing.md#undoing-sealed-work).

### What `rollback-draft` does

It derives the same inverse as `inverse-plan`, marks the patch as a rollback draft, signs it with your author key, and appends it to the queue of the default session (`.prikk/active/default/queue.wal`). The key is found as `commit` finds it: the author seed in your key directory, or `PRIKK_AUTHOR_SEED_FILE`, with `PRIKK_AUTHOR_KEY_ID` naming the key id. [`rollback-draft-verify`](#rollback-draft-verify) checks the draft; `seal` publishes it like any queued patch.

It writes no object file, publishes no ref and does not change the worktree. It does not authorize a rollback by policy. The sealed block takes the ref back to the empty state; a worktree follows with `prikk branch switch <ref>`.

### Options of `rollback-draft`

| option | meaning | default |
|---|---|---|
| `--append-inverse` | required: the one thing this command does | none |
| `-m`, `--message <message>` | required: the message of the draft; not empty | none |
| `path` | the repository | the current directory |
| `--ref REF` | the branch to roll back; a branch only, not a tag | the branch `.prikk/current-branch` names |

### What `rollback-draft` refuses

| the line says | exit | way out |
|---|---|---|
| `rollback-draft requires --append-inverse`, `rollback-draft requires -m <message>`, `rollback-draft message must not be empty` | `2` | Give the option. |
| `precondition not met: ref <name> does not exist in this repository` | `1` | Name a published branch. |
| `invalid name: ref namespace is reserved: tags/v1` (a tag) | `1` | Name a branch. A tag names no queue to append to. |
| `precondition not met: rollback-draft requires an empty active WAL` | `1` | Seal the queued commits first. |
| `integrity error: active WAL has <n> trailing partial bytes; run doctor before rollback-draft`, and the same for a damaged record | `1` | [`doctor --repair-tails`](repair.md#doctor) for a tail; a damaged record: `prikk doctor`. |
| `unsupported object type: the inverse of a RenamePath is not built` | `1` | As for [`inverse-plan`](#what-inverse-plan-refuses). |
| `author-key-retired`: the key that would sign is retired | `1` | The sentence names the files of the key and the way to a new one: [`trust author retire`](trust.md). |
| a closed branch, a trust chain that is not whole, a lock held | `1` | As for `commit`. |

### Output of `rollback-draft`

```text
rollback draft repository: …
ref: heads/main
target block: 3de46a53f4c5011650f50b10a57ad395e27eb76a1a1d51ead9c95a8a460ac3ae
inverse patch: be17fa2fb371117383274be0c8384af8fa8a9f3b2c9faaf3e4ce1371c24334ef
author key: ed25519-8b7423cb7a87238e
WAL sequence: 1
blocks inspected: 2
patches inspected: 2
inverse operations: 4
preview changes: 3
would create: 0
would delete: 3
would replace: 0
  0001 edit-text a.txt
  …
note: this appended a signed inverse Patch draft to the active WAL only
note: the worktree is unchanged by this draft; run `prikk seal`, then `prikk branch switch heads/main`, to apply the inverse
```

There is no JSON form.

## `rollback-draft-verify`

```sh
prikk rollback-draft-verify [path] [--ref REF]
```

`rollback-draft-verify` checks the draft in the queue against the inverse derived now, before you seal it. It writes nothing.

### What `rollback-draft-verify` does

It checks that the queue has no trailing partial record and holds exactly one record; that the record is a patch marked as a rollback draft, carrying an author signature with a real key id; that its operations decode; and that its payload is exactly the inverse patch derived from the selected ref now. It checks nothing else: not the worktree, and none of [what a rollback does not have](../../guide/undoing.md#what-a-rollback-does-not-have). `prikk verify` also counts drafts; that check is weaker, because it has no ref to compare with ([Undoing Sealed Work](../../guide/undoing.md#repository-verification-integration)).

### Options of `rollback-draft-verify`

| option | meaning | default |
|---|---|---|
| `path` | the repository | the current directory |
| `--ref REF` | the ref whose inverse the draft is compared with | the branch `.prikk/current-branch` names |

### What `rollback-draft-verify` refuses

| the line says | exit | way out |
|---|---|---|
| `integrity error: rollback-draft-verify requires exactly one active WAL record` (the queue is empty) | `1` | Make a draft: `rollback-draft`. |
| `precondition not met: rollback-draft-verify requires an active WAL containing only the rollback draft` (more than one record) | `1` | Seal the queue, then make the draft again. |
| `invalid signature: active WAL record <n> is not a rollback draft PatchPurpose` (the record is an ordinary commit) | `1` | The queue does not hold a draft. |
| `integrity error: active rollback draft payload does not match the current inverse plan` | `1` | The ref moved or `--ref` names another ref: make the draft again. |
| `integrity error: active WAL has <n> trailing partial bytes; run doctor before rollback-draft-verify`, and the same for a damaged record | `1` | As for `rollback-draft`. |
| an unknown ref | `1` | As for `inverse-plan`. |

### Output of `rollback-draft-verify`

```text
rollback draft verification repository: …
ref: heads/main
target block: 3de46a53f4c5011650f50b10a57ad395e27eb76a1a1d51ead9c95a8a460ac3ae
draft patch: be17fa2fb371117383274be0c8384af8fa8a9f3b2c9faaf3e4ce1371c24334ef
author key: ed25519-8b7423cb7a87238e
WAL sequence: 1
blocks inspected: 2
patches inspected: 2
inverse operations: 4
decoded operations: 4
note: this validates the active rollback draft against the current inverse plan only; seal, rollback refs, authorization, audit policy, and worktree writes remain separate
```

There is no JSON form.

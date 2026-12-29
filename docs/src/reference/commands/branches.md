# Commands: Branches and tags

## `branch`

```sh
prikk branch [list] [--all] [--format json]
prikk branch create heads/<name> [--from REF|BLOCK-ID]
prikk branch close heads/<name>
prikk branch reopen heads/<name>
prikk branch switch heads/<name>
```

A branch is a ref named `heads/<name>`. These commands list branches, publish a new one at an existing target, close and reopen one, and switch the worktree to one.

### What `branch` does

- **`list`** prints each branch with its RefState id, one per line, in a fixed order. The current branch has a `*`. `--all` also shows closed branches, marked `(closed)`. A received ref (`remotes/…`) is marked `(received)`.
- **`create`** publishes a branch at an existing target. A new branch starts from the current branch unless `--from` says otherwise.
- **`close`** is not a delete: the pointer, the history and every object stay, and nothing is reclaimed. `reopen` opens it again at the same target and changes nothing else.
- **`switch`** switches the worktree and the current branch together.
- **`create --from <ref>` takes the active lock**, which a running `seal` holds for its whole run. It waits for the `seal` as a whole and names the published tip: see [Locking](../concurrency-locking.md).

#### What `--from` and `--target` accept

- **`branch create --from REF`** takes any published ref. A branch ref names its block directly. A tag ref is dereferenced through its tag object, so `--from tags/v1` publishes the new branch at the block that tag names.
- **`tag create --target`** takes a block id or a **branch** ref, and refuses a tag ref. A tag of a tag is outside the model (ref, tag object, block: one hop), and resolving it silently would make `--target tags/v1` and `--target` that tag's own block indistinguishable in history. The refusal names both accepted forms.
- **A bare block id** is held to the same standing in both commands: the block must be in the ancestry of a `heads/*` tip or of a tag's block, and a received ref's history does not count. The id goes through the point resolver that `cat`, `tree` and `extract` use. A block held only through a received ref, or reached by no ref at all (after `prikk received remove`, say), refuses by name, exit `1`, before anything is written: publishing a local branch there would take in history without the trust checks that `archive import --adopt` makes. A block a local branch or tag reaches is unaffected, and so is `--target <branch ref>`. A branch made at a block is written as a ref route writes one: `update_seq: 1`, no previous RefState, no attestations, open.

### Options of `branch`

| option | meaning | default |
|---|---|---|
| `list` | list branches | the subcommand when none is given |
| `--all` (`list`) | also show closed branches, marked `(closed)` | closed branches left out |
| `--format json` (`list`) | print `branch-list-v1` | text |
| `--from REF\|BLOCK-ID` (`create`) | the target: a branch ref, a tag ref, or a block id that a local branch or tag reaches | the current branch |

### What `branch` refuses

Every refusal is exit `1` and writes nothing.

| refusal | the program says (first words) | way out |
|---|---|---|
| a name that is not `heads/<name>` | `invalid name: ref foo is not a local branch ref; expected heads/<name>` | use `heads/<name>` |
| a branch that exists | `branch heads/x already exists` | choose another name |
| a name that is closed | ``heads/z is closed; `prikk branch reopen heads/z` opens it again`` | reopen it |
| `--from` or a branch that does not exist | `ref heads/nope does not exist in this repository` | name a published ref |
| `--from` a received ref (`remotes/…`) | `remotes/heads/main is a received ref, and this command does not accept received refs; received refs are read by …` | the sentence names the readers of a received ref and the adopting import: `prikk bundle import --input <the bundle> --adopt` or `archive import --adopt` |
| a block id held only through a received ref, or reached by nothing | `block <id> is not reached by any local branch or tag; it is held only through the received ref(s) …` | `prikk bundle import --input <the bundle> --adopt` or `prikk archive import <the archive> --adopt`, or `prikk sync seal <ref> --claim <id>` for patches a `sync accept` left; then run the command again. An import adopts a branch whose name is free here: where a local branch of that name exists, the delivery stays under `remotes/` |
| a block id this repository does not hold | `block <id> is not in this repository` | name a block it holds: `prikk log` prints them |
| an id of another kind | ``object <id> is a patch, not a block: `branch create --from` takes a block id that `prikk log` lists, or a ref name`` | give a block id or a ref |
| `create --from <block id>` where the new branch is the unborn current branch and a file is in the way of the block's files | refuses before the publish, as it does for a ref | see the message |
| `switch` to a closed branch | `heads/z is closed; switch to an open branch …` | `prikk branch list` shows the open ones |
| `switch` to a missing branch | ``heads/nope does not exist; run `prikk branch create heads/nope` first`` | create it |
| `close` of a closed branch | `branch heads/z is already closed` | |
| `reopen` of a branch whose history holds a record this repository does not trust | the first finding (`PRIKK-TRUST-…`) and the ways out | the message names them |

`switch` also refuses unsealed work for another ref and a dirty worktree.

#### A closed branch

`prikk branch reopen heads/<name>` opens it again with the same target and prints *reopened branch heads/\<name\> at block \<id\>; nothing in its history changed*. It publishes a new open ref state (the next `update_seq`, the closed one as its previous) under the ref's lock, writes no worktree and queues nothing.

`branch reopen` refuses a branch that is already open (`branch heads/<name> is already open; there is nothing to reopen`), one that does not exist, and one whose history carries work of a signer the repository has removed. The check covers a block anywhere in the history, not only the tip. A signer that was retired is accepted. The refusal counts the findings and names the first with its ways out, told apart by what happened to the key:

- A key removed by mistake, or whose holder left, is added back (unless it was retired under another id) and retired; then the reopen is run again.
- A compromised key is never added back. `heads/<name>` stays closed, and the message names the newest block of the branch whose whole history the repository trusts, to make a new branch from (`prikk branch create heads/<new> --from <block>`). Where no block is free of that work, it says so and names no command.

Until it is reopened, every command that would extend the branch refuses before its first write with ``heads/<name> is closed; `prikk branch reopen heads/<name>` opens it again`` (exit `1`; `branch-closed` is that refusal's `refusal-v1` id, which no writer prints, because none has a `--format json` form). The commands are listed in [Lifecycle: a ref](../data-model-lifecycle.md#lifecycle-a-ref), with those that do not extend the branch and so are not refused.

- A closed current branch refuses a writer that defaults to it with that sentence, then the way to work on another branch. Only `commit`, `seal` and `rollback-draft --append-inverse` refuse a closed current branch they default to.
- A command that does not write to the branch reads it: `log`, `worktree-status`, `tree`, `cat`, `diff`, `extract`, every `checkout` mode, `inverse-plan`, `rollback-preview`, `rollback-draft-verify` and `bundle preview` answer without `--ref` exactly what they answer with `--ref heads/<name>`. So do `branch create` without `--from` (as `--from heads/<name>`) and `doctor --rebuild-caches`, which write a new branch and derived caches, not to this one.
- Every report names the branch `.prikk/current-branch` names, open or closed. `status`, `log` and `worktree-status` print *current branch: heads/main (closed)* and give `"current_branch": "heads/main"` in `--format json`; `branch list --all` stars the row and gives it `"current": true` beside `"closed": true`. Exit `0`. A pointer naming a ref that does not exist keeps the *unresolved* line, `null` and no star. Reporting the branch is not defaulting to it.
- `mv` still works on a closed current branch: it moves the file and declares the rename, and extends no branch. The next commit takes the rename and must name an open branch, `prikk commit --ref heads/<open>` then `prikk seal --ref heads/<open>` (a plain `commit` refuses with the sentence above). `branch switch` refuses, naming the rename declaration, until `prikk mv <new> <old>` takes it back.

Closing is not a lock against a key holder: a holder of a trusted signing key can publish whatever the key may publish, including a reopen. An older prikk opens a closed branch by sealing onto it ([what older releases left](../release-compatibility.md#what-older-releases-left)).

### Output of `branch`

```text
$ prikk branch
* heads/main 560bad09938f1887791c11285d30b91978602ad096483466cd79df69f3cb487d
$ prikk branch create heads/x
created branch heads/x
target block: 10a02e98d189a9fff2ee1f0bf4a0f2210474321e1bd4181cbc37bd14292aa5dc
RefState: 2d339c72c313dd68a8718c62e8cac047d285dcf0e8905c98494e08d8d8431273
update_seq: 1
$ prikk branch switch heads/y
switched from heads/main to heads/y
files written: 0
files unchanged: 1
files deleted: 0
```

A repository with no published branch prints `no branches`, and the current branch's line says it has no published history yet. `--format json` prints `branch-list-v1` ([JSON](../json.md#branch-list-v1)).

## `tag`

```sh
prikk tag [list] [--format json]
prikk tag create tags/<name> --target <ref|block> [-m|--message <message>]
```

A tag is a ref named `tags/<name>` that names one block. `tag create` publishes it at an existing target.

### What `tag` does

- **`tag create --target <ref>` names the ref's tip as the command reads it, before it writes.** The `target block:` line it prints is that block, and the tag is written at it.
- A publication that completes while the command waits for a container lock to write the tag (the object store's, or the pointer index's) is **not reflected**. The tag then names a tip the ref really had when the command read it, older than what was published while it waited. This is the same with the wait off (`PRIKK_LOCK_WAIT_SECONDS=0`).
- **`tag create` takes no active lock for its work, on purpose.** Beside a long `sync seal` it interleaves instead of waiting for it. After publishing, it tries once for the lock, only to keep its history judgement, and goes on without it if it is taken: see [Locking](../concurrency-locking.md).
- **To tag the tip a running `seal` is publishing,** run `tag create` after that `seal` has returned. `prikk unlock`, with no argument, lists the locks still held and changes nothing.
- What `--target` accepts: [What `--from` and `--target` accept](#what---from-and---target-accept).

### Options of `tag`

| option | meaning | default |
|---|---|---|
| `list` | list tags | the subcommand when none is given |
| `--format json` (`list`) | print `tag-list-v1` | text |
| `--target <ref\|block>` (`create`) | the target: a branch ref, or a block id that a local branch or tag reaches. Required | |
| `-m`, `--message <message>` (`create`) | the tag's message | none |

### What `tag` refuses

Every refusal is exit `1` unless a code is given, and writes nothing.

| refusal | the program says (first words) | way out |
|---|---|---|
| no `--target`, or a `--message` without a value (exit `2`) | `tag create requires --target <ref\|block>` | give the option |
| a name that is not `tags/<name>` | `invalid name: ref namespace is reserved: heads/t` | use `tags/<name>` |
| a tag that exists | `integrity error: tag tags/v1 already exists` | choose another name |
| `--target` names a tag | `--target names a tag (tags/v1); pass the block id it points at, or a branch ref` | pass the block id, or a branch ref |
| `--target` names a ref that does not exist | `ref heads/nope does not exist in this repository` | name a published ref |
| a block id this repository does not hold | `--target block <id> does not exist` | |
| a block id held only through a received ref, or reached by nothing | `tag create --target <id>: block <id> is not reached by any local branch or tag; it is held only through the received ref(s) …` | the same as for `branch create`, above |

### Output of `tag`

```text
$ prikk tag create tags/v1 --target heads/main -m first
created tag tags/v1
tag object: 4b6d48bfdc15953b2c693a8cd4bb37a61e24a0d86816b0f8f512b6294779d1b7
target block: 10a02e98d189a9fff2ee1f0bf4a0f2210474321e1bd4181cbc37bd14292aa5dc
RefState: c50df97fc8c5a1793e149a6e95d9bf03e41519e258ccf0c0a69aaacec559b7f6
$ prikk tag
tags/v1 10a02e98d189a9fff2ee1f0bf4a0f2210474321e1bd4181cbc37bd14292aa5dc
```

With no tag, `tag` prints `no tags`. `--format json` prints `tag-list-v1` ([JSON](../json.md#tag-list-v1)).

## `ref`

```sh
prikk ref complete <ref> [--plan-only]
```

`ref complete` finishes another adopted key's interrupted publication of a branch or tag. `--plan-only` prints the plan, writes nothing and needs no seed.

### What `ref` does

- **`<ref>` is a local branch or tag ref** (`heads/<name>` or `tags/<name>`). The command completes only a ref whose pointer leads its log by exactly one coherent transition: a publication that stopped after the pointer and before the log record. Every condition is checked before the first write. What a stopped publication leaves, and how `verify` reports it: [Durability](../durability-recovery.md#ref-pointer-and-ref-log-recovery).
- **After a command that writes a branch was stopped,** run `prikk verify` before anything else; the way out depends on what it names: see [the entry](../../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped).
- **The real run signs one record of the ref's log** with your maintainer key, which must be adopted here, under the active lock. It then prints `<ref> completed: RefState <id>`. The key that started the publication need not be the one that completes it.
- **If the ref's log ends in an incomplete record,** the plan says how many bytes (`partial tail to remove: N byte(s)`), and the run removes those bytes before it appends. A tail too short to carry the ref's name key is not recognised: the plan says `0 byte(s)`, the record lands behind the tail, the run exits `0` and `verify` then fails ([the entry in Troubleshooting](../../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped)). `ref complete` is **not** `doctor --repair-tails`: the two are not interchangeable. `prikk verify` says whether the repository is sound afterwards.
- **`--plan-only` needs no seed.** It prints the configured key id (from the `.key-id` file beside the seed, or `PRIKK_MAINTAINER_KEY_ID`) and what the real run needs, and never opens the seed. The real run still proves the seed.

### Options of `ref`

| option | meaning | default |
|---|---|---|
| `<ref>` | the branch or tag whose publication to finish | required |
| `--plan-only` | print the plan and write nothing | the real run |

### What `ref` refuses

| refusal | the program says (first words) | way out |
|---|---|---|
| no ref, or a second ref (exit `2`) | `ref complete requires <ref>`, `ref complete accepts at most one ref` | name one ref |
| a ref that is not `heads/…` or `tags/…` | `ref foo is not a local branch or tag ref; expected heads/<name> or tags/<name>` | use a branch or tag ref |
| a ref with no pointer | `heads/nope has no pointer; nothing to complete` | |
| a ref that is not a pending completion | `heads/main pointer does not lead the log by exactly one coherent transition; not a pending completion` | nothing to complete |
| a ref another command is publishing | `is being published by another command right now …` | run it again when that command finishes |
| a damaged pointer index, ref log or own log; a leading state whose signature does not verify under the current trust policy; a target that is missing or of the wrong kind; retained WAL evidence that does not match | the sentence of that condition | nothing is written; see [Integrity](../integrity-recovery.md) |
| the real run without a seed | `maintainer signing is required: no seed at <path>. Create one with …` | make the key, as [`key`](start.md#the-route-to-a-new-key-per-platform) says |

### Output of `ref`

The plan and the real run print the same fields, in this order: `ref:`, `leading RefState:`, `original signer:`, `target:`, `log tip:`, `sequence:`, `completing key:`, `partial tail to remove:`. `--plan-only` then prints `the real run needs: the maintainer seed at <path> (…)`, which says whether the seed was found. The real run then prints `<ref> completed: RefState <id>`. `ref` has no `--format json`.

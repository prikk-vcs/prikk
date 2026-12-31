# From Git to prikk

If you know Git, prikk's commands look familiar and several of them mean something different. `commit` does not publish. There is no `HEAD` and no staging area, though a current branch exists, and `branch switch` moves it. `seal` has no Git counterpart. Nothing errors when you read a prikk word as a Git word: the command simply does something else.

Prikk is not a Git wrapper, does not use `.git/`, and is not a production replacement for Git. This page is a vocabulary map for a person; it imports no Git history: carrying history from another system is the work of a separate project ([Current State](current-state.md#related-projects)).

## Command correspondence

| Git | prikk | What differs |
|---|---|---|
| `git init` | [`prikk init`](commands/start.md#init) | Same idea: create the repository layout. |
| `git clone` | — | **Missing.** [`prikk bundle import`](commands/share.md#bundle) reads a bundle file into an untrusted `remotes/<ref>` pointer, with no worktree and no local branch. With `--adopt` a branch signed by an adopted key becomes a local branch and its files are written. There is no network transport: you move the files. |
| `git fetch` | [`prikk sync have <ref>`](../guide/sync.md#the-loop-as-a-person-actually-runs-it) (you) → `prikk sync build` (them) → `prikk sync accept <file>` (you), or `prikk bundle import` | **File-based, and never merged.** `bundle import` records an untrusted `remotes/<name>` pointer; `sync accept` records no pointer and holds the patches as pending claims. |
| `git pull` | [`prikk bundle import --input <file> --adopt`](commands/share.md#bundle), or fetch as above, then `prikk sync seal <ref> --claim <id>`, or `prikk merge-evidence` → `prikk merge-plan` → `prikk merge` | **One verb when the bundle extends your branch:** `--adopt` advances it and writes the files. `sync seal` when received patches extend your ref; the three merge steps when the histories diverged. |
| `git push` | — | **No counterpart.** You produce the artifact (`prikk sync build`, `prikk bundle export`) and the other side accepts it. prikk never writes into another repository. |
| `git add` (staging) | — | **Missing.** `prikk commit --from-worktree` always takes the whole worktree, minus what `.prikkignore` names ([Ignoring Files](../guide/ignore.md)). You cannot stage part of a change. |
| `git mv` | [`prikk mv <old> <new>`](commands/record.md#mv) | **A declaration, authored into the next commit.** It moves the file and records the rename. If `<old>` is already moved on disk, it records the declaration alone and touches no bytes. |
| `git commit` | [`prikk commit --from-worktree -m <message>`](commands/record.md#commit) | **Two-phase.** `commit` only queues a signed patch; nothing is published ([below](#commit-versus-seal-a-two-phase-model)). The message is stored as signed evidence ([below](#messages-are-stored-author-names-and-dates-are-not)). |
| — | [`prikk seal --allow-no-audit`](commands/record.md#seal) | **No Git counterpart.** It publishes the queue as a signed block and moves the branch ref. Until then `log` and a peer see nothing. |
| `git status` | [`prikk status`](commands/record.md#status) + [`prikk worktree-status`](commands/record.md#worktree-status) | **Split in two.** `status` reports the repository, the queue and the current branch; `worktree-status` reports the worktree's drift against the baseline `commit` would use. |
| `git log` | [`prikk log`](commands/read.md#log) | The history behind a branch, a tag or a block: the blocks along the side each merge was made into, newest first, with their metadata and the patch's message under its block. **No author name or date**: none is stored. `prikk show` prints the author's key id. |
| `git show` | [`prikk show <block-id\|patch-id>`](commands/read.md#show) | **One block or patch, as its operations,** with the content each carries, not a unified diff. |
| `git ls-tree -r` | [`prikk tree [--ref <ref\|block-id>] [--prefix <p>]`](commands/read.md#tree) | **Files only, no directory entries,** with mode, exact size and text or binary. `--prefix` matches whole path components. |
| `git show <rev>:<path>` | [`prikk cat --path <p> [--ref <ref\|block-id>]`](commands/read.md#cat) | **Bytes, bounded.** `--max-bytes` refuses anything larger and writes nothing. Binary content refuses a terminal and names `--output`. |
| `git archive <rev> \| tar -x -C <dir>` | [`prikk extract --ref <ref\|block-id> <dir>`](commands/read.md#extract) | **Only a new directory.** It refuses an existing target, and writes no history or worktree state into it. |
| `git diff A B` | [`prikk diff --from <ref\|block-id> --to <ref\|block-id>`](commands/read.md#diff) | Unified hunks for text changes. A rename shows only where history declares one (`prikk mv`), never guessed from similarity. |
| `git diff` (worktree against `HEAD`) | [`prikk diff`](commands/read.md#diff) | **What `commit` would author, with content.** There is no index, so a new file is an `added` entry and there is no list of untracked files. Ignored paths never appear. |
| `git branch` | [`prikk branch list`](commands/branches.md#branch) / `branch create heads/<name>` | The same in spirit. |
| `git branch -d` | `prikk branch close heads/<name>` | **Diverged.** Closing marks the branch; nothing is deleted. A closed branch takes no `seal`, `merge --into`, `sync seal` or `commit` until `prikk branch reopen heads/<name>` ([Data Model Lifecycle](data-model-lifecycle.md#lifecycle-a-ref)). |
| `git checkout <branch>` / `git switch` | [`prikk branch switch heads/<name>`](../guide/faq.md#how-do-i-switch-branches) | **Stricter.** It refuses a dirty worktree and unsealed work for another branch, and never touches untracked files ([below](#a-current-branch-no-head)). |
| `git checkout -- <path>` / `git restore` | [`prikk cat --path <p> --ref <ref> --output <p> --force`](commands/read.md#cat) for one file; [`prikk checkout --patch-materialize`](commands/read.md#planning-with-checkout) for the whole ref | **One file by `cat`; the whole ref by `checkout`, plan first** (`--plan-only`, `--snapshot-plan`, `--patch-plan`), which has no pathspec. |
| `git tag` | [`prikk tag create tags/<name> --target <ref\|block> [-m <message>]`](commands/branches.md#tag) | **The tag's message is stored,** as a commit's is. |
| `git merge` | [`prikk merge-evidence`](commands/merge.md#merge-evidence) → [`prikk merge-plan`](commands/merge.md#merge-plan) → [`prikk merge --allow-no-audit`](commands/merge.md#merge) | **Three steps.** `merge` runs only a merge that evidence proved confluent; any other refuses. **Two sides that edit one text file never merge, however far apart the edits are:** [When the two edits conflict](../guide/more-than-one-machine.md#when-the-two-edits-conflict). |
| `git rebase` / `git cherry-pick` | — | **Missing.** The nearest is `prikk sync seal --claim <id>`, which seals one already-received patch. |
| `git reset --soft HEAD~1` (your newest unpushed commit) | [`prikk uncommit <patch-id> [--plan-only]`](commands/record.md#uncommit) | **Only your newest queued commit.** The patch leaves the queue and is kept in the recovery log; the worktree is unchanged. Sealed history is never touched. `prikk doctor --recovery-restore <run>` puts it back. |
| `git revert` | One change: [`prikk diff`, `cat`, `commit`, `seal`](../guide/undoing.md#undo-one-sealed-change). The whole branch: [`prikk rollback-draft --append-inverse -m <message>`](commands/undo.md#rollback-draft) | **One change is undone by hand.** `rollback-draft` (after `prikk rollback-preview`, before `prikk rollback-draft-verify` and `prikk seal`) makes a preimage-exact inverse of **the whole branch**; `prikk inverse-plan` shows it and writes nothing. A history that contains a `prikk mv` rename is refused. |
| `git stash` / `git submodule` / `git worktree` | — | **Missing.** One worktree per repository. |
| `git gc` | [`prikk compact --pointer-index\|--received-index\|--trust-policy\|--all`](commands/repair.md#compact) | **Not equivalent.** prikk never deletes an object; `compact` reclaims stale index and policy records. |
| `git branch -d -r` / `git update-ref -d refs/remotes/<name>` | [`prikk received remove <remotes/…> [--plan-only]`](commands/share.md#received) | **Removes only the received pointer.** The objects stay, and `prikk verify` reports them as unreached. A real run is restorable through `prikk doctor --recovery-restore` while nothing else has written to the same slot. |
| `git fsck` | [`prikk verify [--format json] [--stop-on-first-error]`](commands/repair.md#verify) | Object, WAL and ref integrity plus the publication-trust classification, in one pass. |
| `git reflog` | [`prikk log --positions`](commands/read.md#log) | Every ref update is a signed, append-only record. `--positions` lists the states a ref held, with each RefState and update sequence; `prikk verify` checks the records, and `bundle export --with-ref-log` carries them. |
| `git config` | [`prikk config get\|set\|unset\|list`](commands/start.md#config) | **Far narrower.** One repository-scoped key exists, `incoming.max-object-bytes`, in `.prikk/config`: never global, never per user. Signing keys come from a per-user key directory, which `PRIKK_*_SEED_FILE` and `PRIKK_*_KEY_ID` override ([Security and Signing](../guide/security-setup.md#current-key-inputs)). |
| no counterpart | [`prikk key generate`/`public`/`status`](commands/start.md#key) | Draws a fresh Ed25519 seed, derives a public key from a seed you hold, or reports whether this machine can sign. |
| no counterpart | [`prikk setup`](commands/start.md#setup) | `init`, a key for each role and `trust maintainer add` in one command. Git commits are unsigned, so `git init` alone is usable. |
| `git blame` / `git bisect` / `git grep` | — | **Missing.** |
| `.gitignore` | [`.prikkignore`](../guide/ignore.md) | **Narrower on purpose.** Literal repository-relative path prefixes: no globbing, no negation, no per-directory files. It binds only where prikk reads the worktree, never at replay or verification ([where it binds](../guide/ignore.md#where-it-binds)). |
| `git remote add` / remote tracking | — | **Missing.** No remote registry and no URL ([below](#file-based-distribution-instead-of-remotes)). |
| no counterpart | [`prikk doctor`](commands/repair.md#doctor) | Diagnostics, and opt-in repairs, each [bounded](integrity-recovery.md#doctor-repair-boundary). |
| no counterpart | [`prikk format upgrade`](commands/repair.md#format) | Moves a repository to a newer format in place, after the verification `prikk verify` runs. There is no downgrade. |
| no counterpart | [`prikk unlock`](commands/repair.md#unlock) | Lists or clears a held file lock ([Locking](concurrency-locking.md#stale-locks-and-manual-cleanup)). |
| no counterpart | [`prikk trust maintainer add/remove/retire/rotate/list/check`](commands/trust.md) | Manages the local maintainer trust set; `statement`, `apply`, `export` and `import` move a trust change between machines. `trust author list` and `trust author retire` list and retire author keys ([Trust and Threats](trust-threat-model.md#retiring-an-author-key-and-work-taken-back)). |
| no counterpart | [`prikk ref complete <ref>`](commands/branches.md#ref) | Finishes an interrupted `branch create`, `tag create`, `sync adopt-tag`, `merge` or `seal` that can be completed, by any adopted maintainer key. |

## Commit versus seal, a two-phase model

Git's `commit` creates a commit object and moves the branch pointer in one step. prikk splits that: `commit` queues a signed patch, and `seal` publishes the queue as a block and moves the ref. A queued commit is not history yet: `log` does not show it and a peer cannot see it. You can queue several commits and seal them together; `seal` is the step that behaves like Git's `commit`.

## A current branch, no `HEAD`

There is no `HEAD` and no detached state. `.prikk/current-branch` names one local branch (`heads/main` in a new repository), and every command that takes `--ref` defaults to it. `prikk branch switch heads/<name>` moves the worktree and the pointer together, and refuses a dirty worktree and unsealed work queued for another branch. An explicit `--ref` works on every command without switching.

## Messages are stored; author names and dates are not

`prikk commit -m <message>` requires a non-empty message and stores it as a signed field of the patch; `prikk log` prints it under its block. Changing a message changes the patch id, as changing an operation does: the message is evidence, not an annotation. A tag's message is stored too.

**An author display name and a commit date are not stored, and the date never will be.** The author is a key: every patch carries the id of its author key and is signed with it. `prikk show` prints `author ed25519-… (sound), key <hex>`, and `prikk trust author list` lists the keys. The creation time is fixed at zero, so object ids stay the same on every machine ([Platforms](platform-support.md#non-linux-ci-conformance)); prikk stores no display name.

## File-based distribution instead of remotes

The binary has no remote registry, no URL and no network transport. History moves as a file you produce and hand over:

- [`prikk bundle export`/`import`/`verify`](commands/share.md#bundle): one ref's history, self-contained, in one file.
- [`prikk archive export`/`verify`/`import`](commands/share.md#archive): a whole repository, every ref and every object, in one file ([Archive Format](archive-format.md)).
- [`prikk sync`](../guide/sync.md) with `summary`, `compare`, `have`, `build`, `accept`, `pending`, `seal`, `tags`, `adopt-tag` and `unaccept`: an incremental exchange, still files.

What you receive does not become local history by itself. `bundle import` and `archive import` record an untrusted `remotes/<name>` pointer that `log`, `merge-evidence` and `merge` read. With `--adopt` they land a branch signed by an adopted key as a local branch. `sync accept` records no pointer: it holds the patches as pending claims, which `sync pending` lists and `sync seal` seals.

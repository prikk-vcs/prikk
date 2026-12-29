# First Run

This page is about your own signing keys: where they live, and the one command, `prikk setup`, that makes them. Every `prikk commit` needs an author key of your own and every `prikk seal` a maintainer key. The [Tutorial](tutorial.md) makes the same keys one command at a time, so you can read either first.

## The fast path: `prikk setup`

`prikk setup` runs `init`, makes both keys, and adopts the maintainer key into the new repository. Its options and refusals are at [`setup`](../reference/commands/start.md#setup).

```sh
prikk setup ./my-repo
```

```
initialized Prikk repository at ./my-repo/.prikk
trusted maintainer key: ed25519-ae6b8ffa7f4071bf
adopted maintainer keys: 1

your keys are in /home/you/.config/prikk
every new shell finds them -- nothing to export

next steps:
  prikk commit -m "<message>"
  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
```

**There is nothing to export and nothing to copy.** Both seeds are files in your key directory, and every later `prikk` run finds them there. Commit and seal directly; the [Tutorial](tutorial.md) shows what they print and what to check afterwards:

```sh
echo "hello prikk" > ./my-repo/readme.txt
(cd ./my-repo && prikk commit -m "genesis")
(cd ./my-repo && prikk seal --allow-no-audit)
```

**Each new key gets its own key id.** A key id is the name a signature carries: `ed25519-` and the first 16 hex characters of the public key, written beside the seed. Two people who each ran `setup` can exchange history, and each adopts the other's maintainer key under its own id. The id is a name, not a proof. What makes it an identity is that a repository binds one id to one public key. `prikk key status` shows the id in effect and where it came from; [Key ids](../reference/commands.md#key-ids) says how the id is resolved.

**The trust decision is always shown, never made silently.** `trusted maintainer key: <id>` is the line `prikk trust maintainer add` prints. Adopting a maintainer key is a trust act, and `setup` removes the typing, not the seeing.

## Where your keys live

One directory, per platform, and prikk resolves it itself:

| platform | key directory |
|---|---|
| Linux, macOS, BSD | `$XDG_CONFIG_HOME/prikk`, or `$HOME/.config/prikk` when `XDG_CONFIG_HOME` is unset |
| Windows | `%APPDATA%\prikk` |

It holds `author.seed` and `maintainer.seed`, each with a key-id file beside it (`author.key-id`, `maintainer.key-id`) that holds the id of that seed. **A key-id file must belong to its seed.** If it holds another id (a replaced seed, a copied file, hand-edited content), signing is refused and `prikk key status` reports the key unusable, naming the file and both ids. To sign under an id of your choosing, set `PRIKK_AUTHOR_KEY_ID` or `PRIKK_MAINTAINER_KEY_ID`; never edit the file.

On Unix the directory is mode `0700` and each file `0600`, and **prikk refuses to read a seed file that group or others can read**, naming the mode and the `chmod` that fixes it. On Windows there are no mode bits: the directory relies on `%APPDATA%` being per-user by the platform's access rules. It is the one place where prikk accepts inherited permissions, because they are the right ones. Each refusal, with its way out, is under [Setup and keys](troubleshooting.md#setup-and-keys) in Troubleshooting.

**`--author-seed-out <path>` and `--maintainer-seed-out <path>` put `setup`'s seeds elsewhere.** A seed written elsewhere is not found automatically, so `setup` prints the `PRIKK_AUTHOR_SEED_FILE` or `PRIKK_MAINTAINER_SEED_FILE` line that points at it, and the key id. The id is in `<path>.key-id`, beside the seed, and is found from there. It is printed, not exported, because an exported `PRIKK_*_KEY_ID` would override the file.

**The directory you name must already exist.** `setup` and `key generate --out` do not create it, because where a secret lives is your choice. They check it before anything is written, and refuse a missing directory, a file where a directory should be, and (on Unix) a directory you cannot write to. Nothing is left behind: no repository, no file. The message names the `mkdir -p` or `chmod u+wx` that fixes it ([Setup and keys](troubleshooting.md#setup-and-keys)). A path inside prikk's own key directory is the one place prikk creates for you.

**`prikk key generate --out <path>` writes the seed and `<path>.key-id`** and never prints the seed. Each file is written to a temporary and published whole by a no-replace rename, so a killed run leaves it absent or complete. It refuses to overwrite either file, and refuses a path inside `.prikk` (exit `2`). On Windows it refuses outright: [the route to a new key, per platform](../reference/commands/start.md#the-route-to-a-new-key-per-platform). `key generate` without `--out` prints the seed instead, and prints a note that it is in your terminal scrollback. What it prints is at [`key`](../reference/commands/start.md#key).

**The seed is read from a file, never from an argument.** An argument would put key material into shell history and into `/proc/<pid>/cmdline`, which every user can read on Linux. `prikk key public --seed-file <path>` derives the public key of a seed you moved or brought.

**The seeds are not recoverable.** There is no copy in the repository, no keyring, no escrow. Lose the author seed and you cannot sign patches under that identity again. Lose the maintainer seed and you cannot seal to a repository that already trusts it. Back up the key directory as you back up anything you cannot regenerate.

## After a reboot

Nothing to do. A new shell, a new terminal or a reboot changes nothing: `prikk commit` and `prikk seal` keep working with no setup.

**If you put a seed elsewhere with `--*-seed-out`,** that one is the exception, because prikk does not look there on its own. Export its `PRIKK_*_SEED_FILE` in your shell profile, or move the file into the key directory and drop the variable:

```sh
export PRIKK_AUTHOR_SEED_FILE="$HOME/keys/author.seed"
```

### A seed in the environment is not read

A seed in the environment leaks into process listings, shell history and every child process, and stays in profiles long after the key has changed. So prikk reads a seed only from a file. **`PRIKK_AUTHOR_SEED` and `PRIKK_MAINTAINER_SEED` are ignored:** either may sit in your shell profile, and prikk neither reads it nor objects to it. Remove it anyway, because it is a secret in a file for no reason. To see which key is in effect before you commit anything:

```sh
prikk key status
```

It names the file each role resolves to and whether it is usable: [Can I Sign Here?](security-setup.md#can-i-sign-here).

## Which key is which

Two independent roles, two independent seeds:

- **The author key** signs the patch a `commit` queues. It needs no trust registration at all.
- **The maintainer key** signs the block, ref state and ref update a `seal` publishes. It must be adopted with [`trust maintainer add`](../reference/commands/trust.md#trust-maintainer-add) first.

**Trust is per repository.** The maintainer key is adopted into one repository's trust policy, so **the same maintainer key must be adopted again in every repository you seal in.** An author key has no such step anywhere, which is why it travels for free: [Security and Signing Setup](security-setup.md) has the trust model.

`setup` makes one key of each role, but a seed works as either. `key generate --out <path>` prints the maintainer's next steps, because that role needs a visible trust step, and says the same seed works as an author key with no trust step. Where `<path>` is `author.seed` in the key directory, it prints that there is no trust step.

## A second project

```sh
prikk setup ./second-project
```

```
initialized Prikk repository at ./second-project/.prikk
reusing the maintainer key ed25519-ae6b8ffa7f4071bf from /home/you/.config/prikk
trusted maintainer key: ed25519-ae6b8ffa7f4071bf
adopted maintainer keys: 1

using your keys in /home/you/.config/prikk
every new shell finds them -- nothing to export

next steps:
  prikk commit -m "<message>"
  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
```

**`reusing`, and `using` for `your keys are in`, are the whole difference.** `setup` found the seeds in your key directory, so it made and wrote no key. It initialized the repository and adopted the maintainer key you already have, the one step a new repository needs. Both projects sign with the same identity, which is usually what you want when it is the same person.

**If you want the second project to have its own identity,** give the new seeds their own paths. `setup` prints the `PRIKK_*_SEED_FILE` lines for them, because prikk will not find them on its own:

```sh
prikk setup ./second-project \
  --author-seed-out ~/keys/second-author.seed \
  --maintainer-seed-out ~/keys/second-maintainer.seed
```

A directory that holds nothing yet is finished, not refused. That is what a killed `prikk init`, or a `prikk setup` killed before it adopted a key, leaves: no key adopted, nothing committed or sealed. `setup` says so (*this repository holds nothing yet … setup finishes it*), `init` completes, whole keys are reused, missing ones are made, and the maintainer key is adopted.

### Pointed at a directory that already holds a repository

`setup` refuses before it does anything when the directory holds a repository: history, a queue, or an adopted key. Run on the directory just set up, it says there is nothing to adopt:

```
error: precondition not met: ./second-project already holds a repository, and your maintainer key is already adopted here as ed25519-ae6b8ffa7f4071bf, so there is nothing to adopt; or pick a different directory for a new project
```

Where the key is not in the repository's record (`./old-project`, made by `prikk init`, with a commit queued), the sentence is the command that adopts the key you already have, spelled out from your key directory. A key id and a public key are not secret:

```
error: precondition not met: ./old-project already holds a repository; to use your existing maintainer key here run `prikk trust maintainer add --key-id ed25519-… --public-key …`, or pick a different directory for a new project
```

The sentence depends on what the repository says of your key, read once. Each names a command that works when typed in that state:

| the repository's record says your key is | the sentence names |
|---|---|
| not in it | `prikk trust maintainer add --key-id <id> --public-key <hex>`, with your key's values |
| already adopted as this id | that there is nothing to adopt |
| adopted under another id (a public key is adopted under one id only) | that id: `PRIKK_MAINTAINER_KEY_ID=<that id>` |
| retired (a retired key is not adopted again) | a new key to make, with `prikk key generate --out <path> --role maintainer`, then `trust maintainer add` |
| removed under another id | `trust maintainer add` under that id, and `PRIKK_MAINTAINER_KEY_ID=<that id>` |
| bound to another key: your id belongs there to a different public key | a different id for yours, in `trust maintainer add --key-id <a different id>` and in `PRIKK_MAINTAINER_KEY_ID` |

### The same thing by hand

`setup` composes these steps. Run them yourself to use the keys you have in a repository `init` made:

```sh
cd ./second-project
prikk init .
prikk key status --role maintainer        # the key id line names the id to adopt
prikk trust maintainer add --key-id <that key id> --public-key "$(prikk key public --role maintainer | sed 's/^public key: //')"
```

`prikk commit` needs nothing extra: an author key is registered nowhere. Only `seal` needs the trust act. Without it `seal` refuses with `no maintainer key is adopted in this repository yet`, which is not a fault but the state every new repository starts in ([the third refusal of the Tutorial](tutorial.md#sealing--and-the-second-key)). The `--key-id` must be the id `seal` signs under, which `prikk key status --role maintainer` reports, because `seal` checks the signer against what this repository trusts under that id.

## A seed with no key-id file

A seed with no key-id file beside it signs under the **legacy** id: `author` or `maintainer`, the role word. This is what `prikk key generate` without `--out` leaves if you save the seed alone, so **save both files**. Keys an older `setup` made look like that too ([what older releases left](../reference/release-compatibility.md#what-older-releases-left)) and keep that id: their repositories commit, seal and verify. `setup` reusing such a key says so:

```
note: your author key uses the shared legacy key id `author`, which other installations may also use; for a distinct one, set PRIKK_AUTHOR_KEY_ID and adopt the key under that id in each repository
```

**Every such installation shares those ids, so two of them collide.** One key id binds to one public key in a repository, so:

- history one installation signed under `author` cannot be imported into a repository where `author` is already bound to the other's key;
- a maintainer key cannot be adopted under `maintainer` beside a different one.

Both refusals name the route that works: sign **new** history under a distinct id, either with a key made by `prikk key generate --out <path>` (on Windows: `prikk key generate`, saved by hand) and pointed at by `PRIKK_*_SEED_FILE`, or with an id set by `PRIKK_*_KEY_ID`, and adopt the maintainer key under that id. History already signed under the shared id keeps it. No command re-signs it.

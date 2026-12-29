# Tutorial

This tutorial comes after [Install](install.md). It is one path from an empty directory to a sealed, verified repository: create it, make a commit, seal it, then look at what you built. It meets key setup head on, because `commit` and `seal` each need a key, and a tutorial that hid that would fail at your second command. [First Run](first-run.md) makes the same keys with one command, `prikk setup`.

Prikk is early implementation software and is not a production Git replacement. Work through this tutorial with throwaway content: nothing here claims that prikk is ready to hold history you care about.

## Create a repository

```sh
mkdir sample-repo && cd sample-repo
prikk init
```

```
initialized Prikk repository at /path/to/sample-repo/.prikk
```

`init` creates `.prikk` and nothing else. There is no separate config step.

## Your first commit — and why it needs a key

Add a file and commit it:

```sh
echo "hello prikk" > readme.txt
prikk commit -m "genesis"
```

```
error: author signing is required: no seed at /home/you/.config/prikk/author.seed. Create one with `prikk key generate --out /home/you/.config/prikk/author.seed`, run `prikk setup` in a new project directory, or set PRIKK_AUTHOR_SEED_FILE to an existing seed file
```

**This refusal is the point, not a mistake in the tutorial.** Every commit produces a signed patch, and there is no unsigned mode to fall back to. The refusal names the file prikk looked for. Create it and try again:

```sh
prikk key generate --out ~/.config/prikk/author.seed
prikk commit -m "genesis"
```

On Windows `key generate --out` refuses to write a seed file, and the refusal above names `prikk key generate` and where to save what it prints. Run `prikk setup` in a new directory instead, which makes and adopts both keys: [First Run](first-run.md).

```
recorded worktree patch in active WAL
baseline ref: heads/main
patch id: f92302ec86bbac8ccc26661015fe50136656e66139e5e58d4aeacdff22ffd6f8
WAL sequence: 1
operations: 1
referenced blobs: 1
text edits: 0
  create-file readme.txt
```

**`key generate --out` made a new key, yours alone:** a seed drawn from your system's random source, written with its key id beside it in your key directory, where every later `prikk` run finds it. [First Run](first-run.md#where-your-keys-live) says where keys live, and [Security and Signing Setup](security-setup.md) how to keep them.

The commit is recorded, and nothing is published: the patch sits in the active write-ahead log until you seal. You can commit again before sealing. Prikk queues the patches and seals them together. A commit goes to the current branch, `heads/main` after `init`. This tutorial seals right away.

## Sealing — and the second key

```sh
prikk seal --allow-no-audit
```

`--allow-no-audit` is required on every `seal`. Without it `seal` exits with `2` and `error: seal scaffold requires --allow-no-audit`. Prikk has no audit plugins, so the flag says that you seal without one.

```
error: maintainer signing is required: no seed at /home/you/.config/prikk/maintainer.seed. Create one with `prikk key generate --out /home/you/.config/prikk/maintainer.seed`, run `prikk setup` in a new project directory, or set PRIKK_MAINTAINER_SEED_FILE to an existing seed file; this machine holds an author key and no maintainer key: to make one for this repository, run `prikk key generate --role maintainer --out <path>`, then the `prikk trust maintainer add` line it prints, then set PRIKK_MAINTAINER_SEED_FILE to <path>
```

**A different role, a different key.** `commit` signs as the *author* of a change, and `seal` signs as the *maintainer* who publishes it. Prikk keeps the two apart even when one person holds both roles, because the trust boundary they express differs ([Trust and Threat Model](../reference/trust-threat-model.md) says why). Make the maintainer key and try again. This writes it to the default path, `maintainer.seed` in the key directory, where `seal` looks for it, so you need not set `PRIKK_MAINTAINER_SEED_FILE`:

```sh
prikk key generate --out ~/.config/prikk/maintainer.seed
```

```
wrote seed to /home/you/.config/prikk/maintainer.seed (mode 0600)
key id: ed25519-7cb0bc0c41bb24aa (in /home/you/.config/prikk/maintainer.key-id)
public key: 7cb0bc0c41bb24aaff1d857c3d3265bc5e95610023b6a10b6c8e4845221ca159

next steps:
  prikk trust maintainer add --key-id ed25519-7cb0bc0c41bb24aa --public-key 7cb0bc0c41bb24aaff1d857c3d3265bc5e95610023b6a10b6c8e4845221ca159
…
```

Your key id and public key are your own, not the ones shown here. Seal again:

```sh
prikk seal --allow-no-audit
```

```
error: precondition not met: no maintainer key is adopted in this repository yet; run `prikk trust maintainer add --key-id <id> --public-key <hex>` (a trust policy container that replays empty reads the same way -- run `prikk doctor` if a key was adopted here before)
```

**One more refusal, and it is also expected.** Having a maintainer key is not the same as the repository trusting it. A repository publishes only under keys it was told to trust, once, explicitly. Run the `prikk trust maintainer add` line that `key generate` printed under `next steps:`. It names your key's id and public key:

```sh
prikk trust maintainer add --key-id ed25519-7cb0bc0c41bb24aa --public-key 7cb0bc0c41bb24aaff1d857c3d3265bc5e95610023b6a10b6c8e4845221ca159
```

```
trusted maintainer key: ed25519-7cb0bc0c41bb24aa
adopted maintainer keys: 1
```

This is trust on first use: the public key you adopt for an id is the one the repository holds that id to ([`trust maintainer add`](../reference/commands/trust.md#trust-maintainer-add)). Now seal succeeds:

```sh
prikk seal --allow-no-audit
```

```
sealed active WAL into block
patches: 1
block id: d1b25da3fd954b1c5f0cb843c3983a0e62f87dbe5854fe58d9dc9bf92ae0444c
heads/main RefState: 0bcb84497af4aba3449fed98294c479a0d4014b810e2c657fafce950041f1b6b
```

Your commit is published: a sealed block on `heads/main`, with a ref state recording which block that ref points at.

## Look at what you built

```sh
prikk log
```

```
…
block d1b25da3fd954b1c5f0cb843c3983a0e62f87dbe5854fe58d9dc9bf92ae0444c
  ref-state: 0bcb84497af4aba3449fed98294c479a0d4014b810e2c657fafce950041f1b6b
  update-seq: 1
  kind: Root
  …
  parents: 0
  patches: 1
  …
```

`Root` means this is the first block on this ref: nothing came before it. What `log` prints and its options: [`log`](../reference/commands/read.md#log).

## Check its integrity

```sh
prikk verify
```

```
verified repository: /path/to/sample-repo/.prikk
…
checked blocks: 1
…
```

`verify` re-derives every check from the objects on disk (signatures, structural links, write-ahead log replay) instead of trusting a cached summary, and exits `0` when every check passes: [`verify`](../reference/commands/repair.md#verify).

## Doctor

```sh
prikk doctor
```

```
doctor repository: /path/to/sample-repo/.prikk
…
issue summary: errors=0, warnings=0, info=1
```

`doctor` runs the checks of `verify` and adds repair-oriented diagnostics. It is the command to reach for when something looks wrong. On a healthy repository its one finding is the `info` line that says the scan completed, which is a note and not a problem: [`doctor`](../reference/commands/repair.md#doctor).

## Where to go next

- Hit a refusal this tutorial did not cover? See [Troubleshooting](troubleshooting.md).
- Wondering *why* prikk works this way rather than *how* to make it work? See the [FAQ](faq.md).
- Ready for the rest of the key-handling story? See [Security and Signing Setup](security-setup.md).
- Want the list of every command? See the [Command Surface](../reference/commands.md). The pages of this guide are about tasks, not one page per command.

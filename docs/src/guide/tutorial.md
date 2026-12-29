# Tutorial

This tutorial comes after [Install](install.md). It is one continuous path from an empty
directory to a sealed, verified repository: create it, make a commit, seal it, then look at what you
built. It confronts key setup directly, because `commit` and `seal` both need one and a tutorial that
hides that fails at your second command.

Prikk is early implementation software and is not a production Git replacement. Work through this
tutorial with throwaway content — nothing here is a claim that Prikk is ready to hold history you
care about yet.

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

**This refusal is the point, not a mistake in this tutorial.** Every commit in Prikk produces a
signed Patch — there is no unsigned-commit mode to fall back to. The refusal names the file prikk
looked for; create it and try again:

```sh
prikk key generate --out ~/.config/prikk/author.seed
prikk commit -m "genesis"
```

(On Windows, `key generate --out` refuses to write a seed file, so the refusal above names `prikk key generate` and where to save what it prints; run `prikk setup` in a new directory
instead, which makes and adopts both keys — see [First Run](first-run.md).)

```
recorded worktree patch in active WAL
baseline ref: heads/main
patch id: ...
WAL sequence: 1
operations: 1
referenced blobs: 1
text edits: 0
  create-file readme.txt
...
```

**`key generate --out` made a new key, yours alone**: a seed drawn from your system's random source,
written with its key id beside it in your key directory, where every later `prikk` run finds it. See
[First Run](first-run.md) for where keys live, and [Security and Signing Setup](security-setup.md) for
how to keep them.

The commit is recorded, but nothing has been published — `readme.txt`'s patch sits in the active
write-ahead log until you seal it. You can commit again before sealing; Prikk queues patches and
seals them together. This tutorial seals right away.

## Sealing — and the second key

```sh
prikk seal --allow-no-audit
```

`--allow-no-audit` is required on every `seal`; without it `seal` exits with `error: seal scaffold
requires --allow-no-audit`. prikk has no audit plugins, so the flag says that you seal without one.

```
error: maintainer signing is required: no seed at /home/you/.config/prikk/maintainer.seed. Create one with `prikk key generate --out /home/you/.config/prikk/maintainer.seed`, run `prikk setup` in a new project directory, or set PRIKK_MAINTAINER_SEED_FILE to an existing seed file; this machine holds an author key and no maintainer key: to make one for this repository, run `prikk key generate --role maintainer --out <path>`, then the `prikk trust maintainer add` line it prints, then set PRIKK_MAINTAINER_SEED_FILE to <path>
```

**A different role, a different key.** `commit` signs as the *author* of a change; `seal` signs as
the *maintainer* who publishes it — Prikk keeps the two separate even when one person holds both
roles, because the trust boundary they express is different (see
[Trust and Threat Model](../reference/trust-threat-model.md) for why). Make the maintainer key and try
again. The step below writes it to the default path, `maintainer.seed` in the key directory, where `seal` looks for it, so you do not need
to set `PRIKK_MAINTAINER_SEED_FILE`:

```sh
prikk key generate --out ~/.config/prikk/maintainer.seed
```

```
wrote seed to /home/you/.config/prikk/maintainer.seed (mode 0600)
key id: ed25519-4f6f306d46b9b225 (in /home/you/.config/prikk/maintainer.key-id)
public key: 4f6f306d46b9b2250cb46d85558f30de3a458dbceb4ac7525fd865bf33ec687b

next steps:
  prikk trust maintainer add --key-id ed25519-4f6f306d46b9b225 --public-key 4f6f306d46b9b2250cb46d85558f30de3a458dbceb4ac7525fd865bf33ec687b
...
```

Your key id and public key are your own, not the ones shown here. Seal again:

```sh
prikk seal --allow-no-audit
```

```
error: precondition not met: no maintainer key is adopted in this repository yet; run `prikk trust maintainer add --key-id <id> --public-key <hex>` (a trust policy container that replays empty reads the same way -- run `prikk doctor` if a key was adopted here before)
```

**One more refusal, and it is also expected.** Having a maintainer key is not the same as Prikk
*trusting* it — a repository only publishes under keys it has been told to trust, explicitly, once.
Run the `prikk trust maintainer add` line `key generate` printed under `next steps:`; it names your
key's id and public key:

```sh
prikk trust maintainer add --key-id ed25519-4f6f306d46b9b225 --public-key 4f6f306d46b9b2250cb46d85558f30de3a458dbceb4ac7525fd865bf33ec687b
```

```
trusted maintainer key: ed25519-4f6f306d46b9b225
adopted maintainer keys: 1
```

Trust-on-first-use means whichever public key you adopt for a key id here is the one Prikk holds that
id to from now on. Now seal succeeds:

```sh
prikk seal --allow-no-audit
```

```
sealed active WAL into block
patches: 1
block id: ...
heads/main RefState: ...
...
```

Your commit is now published: a sealed `Block` on `heads/main`, with a `RefState` recording exactly
which block that ref points at.

## Look at what you built

```sh
prikk log
```

```
history repository: /path/to/sample-repo/.prikk
ref: heads/main
current branch: heads/main
block ...
  ref-state: ...
  update-seq: 1
  kind: Root
  ...
  parents: 0
  patches: 1
  ...
```

`Root` means this is the first block on this ref — nothing came before it.

## Check its integrity

```sh
prikk verify
```

```
verified repository: /path/to/sample-repo/.prikk
...
checked blocks: 1
...
```

`verify` re-derives every check from the objects on disk — signatures, structural links, WAL
replay — rather than trusting any cached summary, and exits `0` when every check passes.

## Doctor

```sh
prikk doctor
```

```
doctor repository: /path/to/sample-repo/.prikk
...
issue summary: errors=0, warnings=0, info=1
```

`doctor` runs the same structural checks as `verify` and adds repair-oriented diagnostics — this is
the command to reach for when something looks wrong, not `verify` again. On a healthy repository its
one finding is the `info` line saying the scan completed; that is not a problem, only a note.

## Where to go next

- Hit a refusal this tutorial didn't cover? See [Troubleshooting](troubleshooting.md).
- Wondering *why* Prikk works this way rather than *how* to make it work? See the
  [FAQ](faq.md).
- Ready for the rest of the key-handling story? See [Security and Signing Setup](security-setup.md).
- Want the list of every command? See the [Command Surface](../reference/commands.md). The pages of
  this guide are about tasks, not one page per command.

---

**This tutorial's own command sequence is exercised by an automated test**
(`crates/prikk-cli/tests/installers_and_help/beginners_tutorial.rs`), which runs every command above, in order, against
the compiled binary, and asserts on the same output lines quoted here — including all three refusals. A
change to the CLI that alters any of them fails that test, not just this page.

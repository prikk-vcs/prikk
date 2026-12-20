# Working on More Than One Machine

This guide is for one person (or one team) who works from more than one machine: a laptop and a desktop, say. Each machine has its own repository, and **prikk has no network code**, so a second machine joins by files and by one decision you make on purpose: adopting the key that machine signs with.

Every command below was run on a build of the code this page describes, with two machines standing for two home directories (`laptop` and `desktop`). The output shown is that run's, with the machine's scratch path taken off. Ids of 64 hex digits are shortened with `…` where the digits are not the point; where they are the point (the comparison in [section 3](#3-check-an-author-out-of-band)) they are whole.

## 1. A key per machine

**Each machine runs `prikk setup`** and so has its own AUTHOR key and its own MAINTAINER key, in its own key directory:

```
laptop$ prikk setup laptop/repo
initialized Prikk repository at laptop/repo/.prikk
trusted maintainer key: ed25519-d8be07d1aa988df7
adopted maintainer keys: 1

your keys are in laptop/.config/prikk
every new shell finds them -- nothing to export
```

**Why a key per machine: a secret never travels.** A seed is a file; copying it to another machine puts the secret in two places, and a lost machine then cannot be answered (the [last section](#5-backing-up-a-seed) says what that costs). A second key makes the second machine a second signer that you can add and, if it is lost, retire.

**What this means for authorship.** One person on two machines is **two authors** to prikk: two author key ids, two public keys. Nothing joins them, and nothing needs to. [Section 3](#3-check-an-author-out-of-band) is how you tell, on one machine, that a patch really came from your other one.

## 2. How a second machine joins

Two things have to happen, and both are yours to do: the new machine needs the history, and the first machine needs to **adopt the new machine's MAINTAINER key** before it treats what that key seals as trusted.

**2a. The history reaches the second machine.** The laptop makes a backup of the whole repository; the desktop adopts the laptop's key (trust first) and then imports it with `--adopt`, which lands `heads/main` and its files. A plain `archive import` would put the history beside the branch (`remotes/heads/main`) and leave `heads/main` empty: see [Backup and Restore](backup-restore.md).

```
laptop$ prikk archive export ../../exchange/laptop.archive
exported ../../exchange/laptop.archive
…
laptop$ prikk key status --role maintainer
…
key id: ed25519-d8be07d1aa988df7 (key-file laptop/.config/prikk/maintainer.key-id)
public key: d8be07d1aa988df78acbc45726c7cd33b8168f46d49c1327f80f89f21014cf8f
binding: matches

desktop$ prikk trust maintainer add --key-id ed25519-d8be07d1aa988df7 --public-key d8be07d1aa988df78acbc45726c7cd33b8168f46d49c1327f80f89f21014cf8f
trusted maintainer key: ed25519-d8be07d1aa988df7
adopted maintainer keys: 2
desktop$ prikk archive import ../../exchange/laptop.archive --adopt
…
heads/main: adopted as a local branch
materialized into the worktree: files written: 1, unchanged: 0, deleted: 0
```

**2b. The first machine adopts the second's MAINTAINER key.** Read the key out on the desktop, compare it on the laptop over a channel you trust, then adopt it:

```
desktop$ prikk key status --role maintainer
…
key id: ed25519-3a5842f53d5c23b2 (key-file desktop/.config/prikk/maintainer.key-id)
public key: 3a5842f53d5c23b2a3a63e64e542fd573c82161a709dec41db5d4f8f98511ae8

laptop$ prikk trust maintainer add --key-id ed25519-3a5842f53d5c23b2 --public-key 3a5842f53d5c23b2a3a63e64e542fd573c82161a709dec41db5d4f8f98511ae8
trusted maintainer key: ed25519-3a5842f53d5c23b2
adopted maintainer keys: 2
```

**Where the first machine's key is not on the machine that holds the repository** (a seed kept offline, say), the key that can adopt signs a **statement** with no repository open, and the repository applies it. The trust tip and the block come from `trust maintainer list`'s `for a statement:` line. `trust statement` reads the seed where it is and writes a file; `trust apply` reads no seed:

```
laptop$ prikk trust statement add --key-id <new key id> --public-key <new public key> --trust-tip <hash> --in-history <block> --out ../../exchange/statement.bin
statement written: ../../exchange/statement.bin
action: add (signed by ed25519-d8be07d1aa988df7)
…
laptop$ prikk trust apply ../../exchange/statement.bin
applied: add ed25519-a22407f950960277 (statement signed by ed25519-d8be07d1aa988df7)
…
adopted keys now: ed25519-d8be07d1aa988df7, ed25519-3a5842f53d5c23b2, ed25519-a22407f950960277
```

(This run signed and applied on one machine, since `trust statement` opens no repository and so runs anywhere the seed is. What a statement covers is in the [trust threat model](../reference/trust-threat-model.md#statements-a-trust-change-signed-beforehand).) **Neither route is automatic, and neither is a trust decision made for you:** a key is trusted here from the moment you adopt it and not before.

**Work then moves by `sync` or by `bundle`**, in files, by whatever means you already have. It is not copied here; the loop is in [Sync](sync.md), and what a receiving machine does with what arrives is in [An Author Proposes, the Receiving Maintainer Seals](propose-work.md). With the desktop's key adopted, a patch from the desktop reads `Sound` on the laptop's `sync accept`, and `sync seal` seals it into the same block the desktop made:

```
laptop$ prikk sync accept ../../exchange/artifact.bin --claims-out ../../exchange/claims.txt
accepted sync artifact
…
  claim a5e6e086…: Sound (ed25519-3a5842f53d5c23b2)
laptop$ prikk sync seal heads/main --claims ../../exchange/claims.txt
claim a5e6e086…: sealed 1 patch(es) into heads/main
  block id: c71cf3b4…
```

## 3. Check an author out of band

A patch names the AUTHOR key id that signed it, and **a key id is a name, not a proof**: this repository recorded the key it first saw under that id, and `trust author list` says as much. To check that a patch came from your other machine, compare the key itself, **all 64 digits**, over a channel you trust (OpenPGP-signed mail is one; a call to yourself is another).

On the author's machine:

```
desktop$ prikk key public --role author
public key: c4ae08e850dca12d201cecac5a8ba6bf10f0b739dccb9b92f8edc83a84d06903
```

On yours, `trust author list` shows every author key this repository has recorded (it adopts nothing and writes nothing), and `show` prints the key beside the author of a patch:

```
laptop$ prikk trust author list
author keys recorded on first sight, bound to their id for this repository, and conferring no authority.
  ed25519-c4ae08e850dca12d  c4ae08e850dca12d201cecac5a8ba6bf10f0b739dccb9b92f8edc83a84d06903
  ed25519-f3d45011a6d06d0c  f3d45011a6d06d0cc29b22d7909a8828704f8636c72c14705d1d4a7f87135617
laptop$ prikk show 2452459e…
patches: 1

patch 2452459e…
author ed25519-c4ae08e850dca12d (sound), key c4ae08e850dca12d201cecac5a8ba6bf10f0b739dccb9b92f8edc83a84d06903
```

The two lines are the same 64 digits: this is the desktop. **`sound`** says the signature verifies against the key recorded for that id; it does not say whose machine that is, which is what the comparison is for. A key recorded as `invalid`, `unverifiable` or `unreadable` reads differently (see [JSON Output](../reference/json.md#the-author-key-a-patch-names)). `sync pending --format json` and `status --format json` carry the same key as `author.public_key`. If a damaged repository refuses the listing, the entry in [Troubleshooting](troubleshooting.md) for *`<container> has a damaged entry; no repair exists`* names the ways out.

## 4. When a machine is lost

**Its MAINTAINER key: retire it, or rotate it to a new key.** Both work **without the lost seed**: each writes one unsigned record, on a machine that still has a key, and reads no seed. Look first at what it would do:

```
laptop$ prikk trust maintainer retire --key-id ed25519-3a5842f53d5c23b2 --reason "desktop lost" --plan-only
plan: retiring ed25519-3a5842f53d5c23b2 from the current tips stops nothing verifying: everything ed25519-3a5842f53d5c23b2 signed is before the point
…
nothing was written
laptop$ prikk trust maintainer retire --key-id ed25519-3a5842f53d5c23b2 --reason "desktop lost"
retired maintainer key: ed25519-3a5842f53d5c23b2
from the current tip of 1 ref(s): everything in this repository now stays verifying
trust tip: 182df553…
laptop$ prikk verify
…
publication trust issues: 0
```

**What this does.** Everything the lost key signed **up to the point** keeps verifying (with no `--at`, the point is every local ref's current tip); what it signs **after** does not. A thief who has the seed and signs something new gets a claim that reads `Unverifiable`: `… not adopted here`. `rotate` is the same record with the replacement adopted in it (shown here in a repository with no sealed branch yet, hence *0 ref(s)*) (`prikk trust maintainer rotate --from <lost id> --to <new id> --public-key <new public key>`; the new key is made on the new machine, by `prikk setup` there, or by `prikk key generate --out <path> --role maintainer`, which on Windows is `prikk key generate`, saved by hand as [First Run](first-run.md) shows):

```
laptop$ prikk trust maintainer rotate --from ed25519-3a5842f53d5c23b2 --to ed25519-a22407f950960277 --public-key a22407f9509602771a300d006a54af7c307dd57ba8b917ed086320e293aaca33
rotated maintainer key: ed25519-3a5842f53d5c23b2 to ed25519-a22407f950960277
ed25519-3a5842f53d5c23b2 is retired from the current tip of 0 ref(s): everything in this repository now stays verifying
ed25519-a22407f950960277 is adopted from this record on
```

**What you lose with a lost machine** is what was only there: work not yet sealed and sent, and the seeds. Backups of the repository ([Backup and Restore](backup-restore.md)) are how you keep the first; the next section is the second.

**Its AUTHOR key: there is no command for it yet.** `trust author` has `list` and nothing else, and the lost machine's author key **cannot be retired**. What it means:

- **What the key signed stays recorded and keeps verifying.** The patches stay `sound`, `verify` still exits `0`, and `trust author list` still lists the key:

  ```
  laptop$ prikk trust author retire
  error: usage: prikk trust author list [--format json]
  ```

- **Whoever holds the lost seed can still sign as that author**, and a repository that has recorded the key will read those patches as `sound`. The key comparison of [section 3](#3-check-an-author-out-of-band) cannot tell the thief from you, because it is the same key: a patch under that author id that you did not expect has to be recognised by what it contains.
- This is planned, and is not done. Until it is, treat a lost author seed as a key you cannot take back.

**A damaged repository is not a lost machine.** A repository that is damaged, not lost, is restored from a copy of its `.prikk/`, or, in a new repository that trusts the same maintainers, by `prikk archive import <archive> --adopt`, **never by a plain `archive import`**, which puts the history beside the branch. [Troubleshooting](troubleshooting.md) and [Backup and Restore](backup-restore.md) walk each.

## 5. Backing up a seed

A seed is **a file** (`author.seed` and `maintainer.seed` in your key directory; `prikk key status` prints the path). It is secret key material, and **prikk does not store, encrypt or back up seeds** (see [Security and Signing Setup](security-setup.md)).

- **A backup copy should be encrypted.** What encrypts it is your own tool, not prikk's: OpenPGP is one choice. Keep the copy somewhere other than the machine it protects.
- **Copying a seed (and its `.key-id` file) to a second machine works,** and the second machine then signs as the same key:

  ```
  spare$ prikk key status --role author
  role: author
  source: key-directory
  path: spare/.config/prikk/author.seed
  usable: true
  key id: ed25519-c4ae08e850dca12d (key-file spare/.config/prikk/author.key-id)
  public key: c4ae08e850dca12d201cecac5a8ba6bf10f0b739dccb9b92f8edc83a84d06903
  binding: matches
  ```

  **It is not the recommended route.** The secret then lives in two places, and if either machine is lost, **the key is lost with it**: a MAINTAINER key can then be retired (above), and **an AUTHOR key cannot**. A key per machine ([section 1](#1-a-key-per-machine)) costs one adoption and keeps each loss small.

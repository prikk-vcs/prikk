# Working on More Than One Machine

This guide is for one person (or one team) who works from more than one machine: a laptop and a desktop, say. Each machine has its own repository, and **prikk has no network code**, so a second machine joins by files and by one decision you make on purpose: adopting the key that machine signs with.

Every command below was run on a build of the code this page describes, with two machines standing for two home directories (`laptop` and `desktop`). The output shown is that run's, with the machine's scratch path taken off. Ids of 64 hex digits are shortened with `…` where the digits are not the point; where they are the point (the comparison in [section 3](#3-check-an-author-out-of-band)) they are whole.

## 1. A key per machine

**Each machine runs `prikk setup`** and so has its own AUTHOR key and its own MAINTAINER key, in its own key directory:

```
laptop$ prikk setup laptop/repo
initialized Prikk repository at laptop/repo/.prikk
trusted maintainer key: ed25519-08072f8b5d6113a0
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
key id: ed25519-08072f8b5d6113a0 (key-file laptop/.config/prikk/maintainer.key-id)
public key: 08072f8b5d6113a0947833f2cf8a605cd85b09fcb9bc0049c454a967a20c75d9
binding: matches

desktop$ prikk trust maintainer add --key-id ed25519-08072f8b5d6113a0 --public-key 08072f8b5d6113a0947833f2cf8a605cd85b09fcb9bc0049c454a967a20c75d9
trusted maintainer key: ed25519-08072f8b5d6113a0
adopted maintainer keys: 2
desktop$ prikk archive import ../../exchange/laptop.archive --adopt
…
heads/main: adopted as a local branch
materialized into the worktree: files written: 1, unchanged: 0, deleted: 0
```

**2b. The first machine adopts the second's MAINTAINER key.** Read the key out on the desktop, compare it on the laptop over a channel you trust (all 64 digits), then adopt it:

```
desktop$ prikk key status --role maintainer
…
key id: ed25519-d1d2e062b7c2dab7 (key-file desktop/.config/prikk/maintainer.key-id)
public key: d1d2e062b7c2dab78e6020bd84968d1a1233a4d6950590ccd4597162b8eb3882

laptop$ prikk trust maintainer add --key-id ed25519-d1d2e062b7c2dab7 --public-key d1d2e062b7c2dab78e6020bd84968d1a1233a4d6950590ccd4597162b8eb3882
trusted maintainer key: ed25519-d1d2e062b7c2dab7
adopted maintainer keys: 2
```

**Or by a signed statement.** Where the key that can adopt is not on the machine that holds the repository (a seed kept offline, say), the adoption is a **statement**: an adopted key signs it with no repository open, and the repository applies it. The same adoption, in a copy of the laptop repository from before it adopted anything: the trust tip and the block come from `trust maintainer list`'s `for a statement:` line (`trust statement` reads the seed where it is and writes a file; `trust apply` reads no seed):

```
laptop$ prikk trust maintainer list
adopted maintainer keys, in adoption order:
  1. ed25519-08072f8b5d6113a0  08072f8b…
…
for a statement: --trust-tip 8e0f68e7… --in-history 33a3b6dd…

laptop$ prikk trust statement add --key-id ed25519-d1d2e062b7c2dab7 --public-key d1d2e062b7c2dab78e6020bd84968d1a1233a4d6950590ccd4597162b8eb3882 --trust-tip 8e0f68e7… --in-history 33a3b6dd… --out ../../exchange/statement.bin
statement written: ../../exchange/statement.bin
action: add (signed by ed25519-08072f8b5d6113a0)
…
laptop$ prikk trust apply ../../exchange/statement.bin
applied: add ed25519-d1d2e062b7c2dab7 (statement signed by ed25519-08072f8b5d6113a0)
transitions under the trust tip the statement names: 0
adopted keys at it: ed25519-08072f8b5d6113a0
adopted keys now: ed25519-08072f8b5d6113a0, ed25519-d1d2e062b7c2dab7
```

(This run signed on the laptop, since `trust statement` runs anywhere the seed is. What a statement covers is in the [trust threat model](../reference/trust-threat-model.md#statements-a-trust-change-signed-beforehand).) **Neither route is automatic, and neither is a trust decision made for you:** a key is trusted here from the moment you adopt it and not before.

**Work then moves by `sync` or by `bundle`**, in files, by whatever means you already have. It is not copied here; the loop is in [Sync](sync.md), and what a receiving machine does with what arrives is in [An Author Proposes, the Receiving Maintainer Seals](propose-work.md). With the desktop's key adopted, a patch from the desktop reads `Sound` on the laptop's `sync accept`, and `sync seal` seals it into the same block the desktop made:

```
laptop$ prikk sync accept ../../exchange/artifact.bin --claims-out ../../exchange/claims.txt
accepted sync artifact
…
  claim 5ceffce8…: Sound (ed25519-d1d2e062b7c2dab7)
laptop$ prikk sync seal heads/main --claims ../../exchange/claims.txt
…
  block id: 4c38f69e…
  claim signature: Sound (ed25519-d1d2e062b7c2dab7)
```

**If both machines have worked since they last met,** the next `sync seal` between them refuses, and the way out is not the one that sentence used to give: [section 6](#6-when-both-machines-worked-at-the-same-time).

## 3. Check an author out of band

A patch names the AUTHOR key id that signed it, and **a key id is a name, not a proof**: this repository recorded the key it first saw under that id, and `trust author list` says as much. To check that a patch came from your other machine, compare the key itself, **all 64 digits**, over a channel you trust: OpenPGP-signed mail is one; for one person, reading both screens yourself is another; for a team, a call.

On the author's machine:

```
desktop$ prikk key public --role author
public key: c5a5a02ba37228ba20d7551368d1682c1651195f81c855bab0df3ec8288dad8f
```

On yours, `trust author list` shows every author key this repository has recorded (it adopts nothing and writes nothing), and `show` prints the key beside the author of a patch:

```
laptop$ prikk trust author list
author keys recorded on first sight, bound to their id for this repository, and conferring no authority.
  ed25519-2c9de314fc0d777c  2c9de314fc0d777c5a285f633706a7ef511a8b4b222a33f4fe12681cb4b0c2b9
  ed25519-c5a5a02ba37228ba  c5a5a02ba37228ba20d7551368d1682c1651195f81c855bab0df3ec8288dad8f
laptop$ prikk show 2573bea3…
patches: 1

patch 2573bea3…
author ed25519-c5a5a02ba37228ba (sound), key c5a5a02ba37228ba20d7551368d1682c1651195f81c855bab0df3ec8288dad8f
```

The two lines are the same 64 digits: this is the desktop. **`sound`** says the signature verifies against the key recorded for that id; it does not say whose machine that is, which is what the comparison is for. A patch whose author reads `invalid`, `unverifiable` or `unreadable` reads differently (see [JSON Output](../reference/json.md#the-author-key-a-patch-names)). `sync pending --format json` and `status --format json` carry the same key as `author.public_key`. If a damaged repository refuses the listing, the entry in [Troubleshooting](troubleshooting.md) for *`<container> has a damaged entry; no repair exists`* names the ways out.

## 4. When a machine is lost

**Its MAINTAINER key: retire it, or rotate it to a new key.** Each reads no seed, so it runs on the machine you still have, and writes one record. Look first at what `retire` would do:

```
laptop$ prikk trust maintainer retire --key-id ed25519-d1d2e062b7c2dab7 --reason "desktop lost" --plan-only
plan: retiring ed25519-d1d2e062b7c2dab7 from the current tips stops nothing verifying: everything ed25519-d1d2e062b7c2dab7 signed is before the point
…
nothing was written
laptop$ prikk trust maintainer retire --key-id ed25519-d1d2e062b7c2dab7 --reason "desktop lost"
retired maintainer key: ed25519-d1d2e062b7c2dab7
from the current tip of 1 ref(s): everything in this repository now stays verifying
trust tip: 97d3197f…
laptop$ prikk verify
…
publication trust issues: 0
```

**What this does.** Everything the lost key signed **up to the point** keeps verifying (with no `--at`, the point is every local ref's current tip); what it signs **after** does not. A thief who has the seed and signs something new gets a claim that reads `Unverifiable`: `… not adopted here`.

**`rotate` is the same record with the replacement adopted in it:** `prikk trust maintainer rotate --from <lost id> --to <new id> --public-key <new public key>`.

**The new key is made on the new machine,** by `prikk setup` there, or by `prikk key generate --out <path> --role maintainer`, which on Windows is `prikk key generate`, saved by hand as [First Run](first-run.md) shows.

Here it is in a copy of the laptop repository from before the retire (so a sealed branch is there, as above):

```
laptop$ prikk trust maintainer rotate --from ed25519-d1d2e062b7c2dab7 --to ed25519-de7f56b3ab3aecea --public-key de7f56b3ab3aeceac1c69aff3eb9d613647760e304d73d2bfb6401473c94d675
rotated maintainer key: ed25519-d1d2e062b7c2dab7 to ed25519-de7f56b3ab3aecea
ed25519-d1d2e062b7c2dab7 is retired from the current tip of 1 ref(s): everything in this repository now stays verifying
ed25519-de7f56b3ab3aecea is adopted from this record on
```

**What you lose with a lost machine** is what was only there: work not yet sealed and sent, and the seeds. Backups of the repository ([Backup and Restore](backup-restore.md)) are how you keep the first; the next section is the second.

**Its AUTHOR key: there is no command for it yet.** `trust author` has `list` and nothing else, and the lost machine's author key **cannot be retired**. What it means:

- **What the key signed stays recorded and keeps verifying.** The patches stay `sound`, `verify` still exits `0`, and `trust author list` still lists the key.
- **Whoever holds the lost seed can still sign as that author**, and a repository that has recorded the key will read those patches as `sound`. The key comparison of [section 3](#3-check-an-author-out-of-band) cannot tell the thief from you, because it is the same key: a patch under that author id that you did not expect has to be recognised by what it contains.
- This is planned, and is not done. Until it is, treat a lost author seed as a stolen key you cannot take back.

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
  key id: ed25519-c5a5a02ba37228ba (key-file spare/.config/prikk/author.key-id)
  public key: c5a5a02ba37228ba20d7551368d1682c1651195f81c855bab0df3ec8288dad8f
  binding: matches
  ```

  **It is not the recommended route.** The secret then lives in two places, and if either machine is lost, **treat the key as stolen**: a MAINTAINER key can then be retired (above), and **an AUTHOR key cannot**. A key per machine ([section 1](#1-a-key-per-machine)) costs one adoption and keeps each loss small.

## 6. When both machines worked at the same time

Two machines share `heads/main`. The laptop commits `c` and seals; the desktop commits `e` and seals; then each takes the other's work with `sync` ([Sync](sync.md)). That works, and it ends well:

```
laptop$ prikk sync summary --output ../../exchange/summary.bin
refs: 1
wrote ../../exchange/summary.bin
desktop$ prikk sync compare --summary ../../exchange/summary.bin
heads/main in-sync
refs compared: 1
```

**The two machines now hold the same work, in different blocks.** `sync seal` seals what arrives as a new block of your own branch, on top of your own tip. The laptop's copy of the desktop's `e` is a block of its own, and the desktop's copy of `c` is another, so the two tips differ (`prikk log --ref heads/main --limit 1` on each shows two different blocks) even though the files, and the patches under them, are the same.

**From then on, every `sync seal` between the two refuses.** The laptop works (`f`), the desktop works (`g`), and the desktop takes the laptop's claim:

```
desktop$ prikk sync seal heads/main --claims ../../exchange/claims.txt
error: precondition not met: sync seal heads/main: claim 2f8101f9… builds on block 9172d19f…, which heads/main does not reach (heads/main is at block 6f156a93…); sealing it here would drop the history it was made on -- refusing, nothing was written. To carry it: heads/main exists here, and the history this claim was made on is another line of it, which no branch here holds; no claim can carry it. Take that line in by a bundle and a merge, in each direction. On the other machine run `prikk bundle export --ref heads/main --output branch.bundle`; here run `prikk bundle import --input branch.bundle`, then `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` (it finds the baseline itself: the newest block that both heads/main and remotes/heads/main reach); then the same the other way round: export here, import there, and merge there (if the branch has another name on the other machine, use that name in the first command, and `remotes/<that name>` after `--from`)
```

**Nothing is lost and nothing is damaged;** `sync seal` refuses before it writes anything. The sentence is the route, and it works. Every command below was run; the bundle is kept in `exchange/`, **outside both worktrees** (a file left in a worktree is a new file for the next `commit --from-worktree`), and removed once it has been taken in. Send the laptop's work to the desktop first:

```
laptop$ prikk bundle export --ref heads/main --output ../../exchange/branch.bundle
exported heads/main
tip block: 56f44202…
…
desktop$ prikk bundle import --input ../../exchange/branch.bundle
received remotes/heads/main
…
class: no-local-history
note: no local ref was created or advanced, and no MAINTAINER key was trusted; this repository now holds the received history at remotes/heads/main, …
desktop$ prikk merge --allow-no-audit --into heads/main --from remotes/heads/main
merged remotes/heads/main into heads/main
baseline block: 0ad76cc7…, the newest block both branches reach
shared patches: 2, held by both branches since the baseline: they are part of the baseline the proof starts from, and applied once
parent block: 6f156a93…
adopted target block: 56f44202…
adopted patches: 1
…
materialized into the worktree: files written: 1, unchanged: 4, deleted: 0
```

(`bundle import` says *no MAINTAINER key was trusted* and that `verify` reports the received history as not verified: both machines here already trust each other's key ([section 2](#2-how-a-second-machine-joins)), and the merge is the step that takes the work in.) Then the other way round, the desktop's work to the laptop: the same three commands with the machines swapped. The laptop's merge adopts one patch, the desktop's `g`:

```
desktop$ prikk bundle export --ref heads/main --output ../../exchange/branch.bundle
laptop$ prikk bundle import --input ../../exchange/branch.bundle
laptop$ prikk merge --allow-no-audit --into heads/main --from remotes/heads/main
merged remotes/heads/main into heads/main
baseline block: 56f44202…, the newest block both branches reach
adopted target block: eae3a093…
adopted patches: 1
…
```

Both machines now have the same files, `verify` exits `0` on both, and `sync compare` says `in-sync`:

```
laptop$ ls
a.txt  c.txt  e.txt  f.txt  g.txt
desktop$ ls
a.txt  c.txt  e.txt  f.txt  g.txt
desktop$ prikk sync compare --summary ../../exchange/summary.bin
heads/main in-sync
refs compared: 1
```

Three things to know about it:

- **The merge is needed on each side, where each side has work the other lacks.** Here both did (`f` and `g`). Where only one machine has new work, the other's merge says *remotes/heads/main has no patches to adopt since baseline …* and exits `1`: that side already holds everything the other has, and nothing is wrong. Go on to the other direction.
- **After it the two hold the same work, but not the same tip** (the laptop's is `53b89257…`, the desktop's `eae3a093…`). So **each later exchange between the two is a bundle and a merge, in each direction, not `sync seal`:** measured, the next `sync seal` after the laptop works again refuses with the same sentence.
- **A machine with another name for the branch** uses it: `bundle export --ref heads/<its name>` there, and `remotes/heads/<its name>` after `--from` here.

**When the two edits conflict.** Both machines edit the same line of `a.txt` (`laptop` there, `desktop` here) and seal, and the desktop takes the laptop's bundle:

```
desktop$ prikk merge --allow-no-audit --into heads/main --from remotes/heads/main
error: precondition not met: merge refused: remotes/heads/main is not confluent with heads/main from baseline eae3a093… (outcome: Conflict, reason: pair_conflict)
desktop$ cat a.txt
desktop
desktop$ prikk verify
…
```

Nothing was written: the desktop's `a.txt` is as it was, and `verify` exits `0`. **`prikk merge` does not resolve a conflict** ([Merge](merge.md#conflicts); [why](../reference/patch-algebra.md#conflict-resolution-is-refused-by-design)). **Writing the result you want over your own edit does not settle it:** the desktop wrote `both` into `a.txt` and sealed it, and the laptop's merge of that, run, still refused with `Conflict`, `pair_conflict`. This guide has no route to offer for a line that both machines changed: none was found, and the two machines keep their own text. **Two edits of different lines of one file are refused too, as `Deferred`** ([Patch Algebra](../reference/patch-algebra.md#evidence-outcomes)); a merge takes in work on files that only one side changed.

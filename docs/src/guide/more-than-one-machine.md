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

next steps:
  prikk commit -m "<message>"
  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
```

**Why a key per machine: a secret never travels.** A seed is a file; copying it to another machine puts the secret in two places, and a lost machine then cannot be answered (the [section on backing up a seed](#5-backing-up-a-seed) says what that costs). A second key makes the second machine a second signer that you can add and, if it is lost, retire.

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
trust tip: 885d3041…
```

**What you lose with a lost machine** is what was only there: work not yet sealed and sent, and the seeds. Backups of the repository ([Backup and Restore](backup-restore.md)) are how you keep the first; the next section is the second.

**Its AUTHOR key: retire it, in every repository that should stop calling its work `sound` (0.72.0, format 12).** Whoever holds the lost seed can still sign as that author, and a repository that has recorded the key reads those patches as `sound`: the key comparison of [section 3](#3-check-an-author-out-of-band) cannot tell the thief from you, because it is the same key. `prikk trust author retire` is the answer, and **it is local: each repository that should stop trusting the key runs it.**

```text
prikk format upgrade --to 12                         # once per repository; every prikk older than 0.72.0 is refused from then on
prikk trust author retire --key-id <ID> --plan-only  # what would change, and writes nothing
prikk trust author retire --key-id <ID> --reason "laptop lost"
```

- **`<ID>` is in `prikk trust author list`.** A key this repository has not recorded is refused; a repository below format 12 is refused, naming the upgrade.
- **What changes:** patches under the key that are **not on one of your branches** (queued, pending after a `sync accept`, received) read `retired` in `show`, `status --format json`, and `sync accept` and `sync pending` (per patch in `--format json`; in text, each of the two ends with one line for each retired key that has work there, so the person who seals is told: `retired author key: 2 of these patch(es) are under ed25519-…`), where they read `sound`. `verify` prints nothing for it and nothing is refused: whoever seals the work decides. **Work already on one of your branches stays `sound`, whoever wrote it** (the point is *from now*); so seal what is yours and pending first, or accept that it reads `retired`.
- **`commit` and `rollback-draft` will not sign with the key** on this machine either (`author-key-retired`; nothing is written). If this machine is the one whose seed you still hold, the sentence prints the two files by path, and the command for this platform makes the new key: after you move the two files away, `prikk key generate --out <that folder>/author.seed` on Linux and macOS, and on Windows, where `--out` is refused, `prikk key generate`, which prints the seed and the key id, and you save them as `author.seed` and `author.key-id` in that folder (the sentence says where).
- **There is no un-retire**, and no second retirement (it says *nothing to do*, exit 0). A key retired by mistake is replaced by a new one; what it signed stays as it is.
- **Work that was accepted and is still pending under the key can be taken back:** `prikk sync pending` lists it, and `prikk sync unaccept <patch-id>...` takes back exactly the patches named (see [Sync](sync.md#taking-accepted-work-back)). It stays on this disk, and **it comes back if you later accept from the same branch** (a later delivery carries the earlier work it builds on): know that before you take back a thief's work, and look at `prikk sync pending` before you seal.
- **Your other machines, and anybody you sent work to, still call the key's work `sound`** until they retire it too. An archive made from a repository that holds pending work under a retired key carries it, and a repository made from that archive calls it `sound` unless it is given this repository's trust record first (`prikk trust export <file>` here, `prikk trust import <file>` there, before `prikk archive import`); `archive export` says so.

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

  **It is not the recommended route.** The secret then lives in two places, and if either machine is lost, **treat the key as stolen**: a MAINTAINER key can then be retired (above), and an AUTHOR key can be retired in each repository that should call its work `retired` (`prikk trust author retire`, 0.72.0, format 12; it is local to the repository that records it, and what it signed on a branch stays `sound`; see the lost-machine route above). A key per machine ([section 1](#1-a-key-per-machine)) costs one adoption and keeps each loss small.

## 6. When both machines worked at the same time

Two machines share `heads/main`. The laptop commits `c` and seals; the desktop commits `e` and seals; then each takes the other's work with `sync` ([Sync](sync.md)). That works, and it ends well:

```
laptop$ prikk sync summary --output ../summary.bin
desktop$ prikk sync compare --summary ../summary.bin
heads/main in-sync
refs compared: 1
```

**The two machines now hold the same work, in different blocks.** `sync seal` seals what arrives as a new block of your own branch, on top of your own tip. The laptop's copy of the desktop's `e` is a block of its own, and the desktop's copy of `c` is another, so the two tips differ (`prikk log --ref heads/main --limit 1` on each shows two different blocks) even though the files, and the patches under them, are the same.

**From then on, every `sync seal` between the two refuses.** The laptop works (`f`), the desktop works (`g`), and the desktop takes the laptop's claim:

```
desktop$ prikk sync seal heads/main --claims ../claims.txt
error: precondition not met: sync seal heads/main: claim 39df0295… builds on block c13f83ef…, which heads/main does not reach (heads/main is at block a56e829b…); sealing it here would drop the history it was made on -- refusing, nothing was written. To carry it: heads/main exists here, and the history this claim was made on is another line of it, which no branch here holds; no claim can carry it. Take that line in by a bundle and a merge, in each direction. On the other machine run `prikk bundle export --ref heads/main --output ../branch.bundle`; here run `prikk bundle import --input ../branch.bundle`, then `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` (it finds the baseline itself: the newest block that both heads/main and remotes/heads/main reach); then the same the other way round, with `../branch-back.bundle`: export here, import there, and merge there (the files are written beside the repository, not in it: a file in the worktree is committed with the next commit; if the branch has another name on the other machine, use that name in the first command, and `remotes/<that name>` after `--from`)
```

**Nothing is lost and nothing is damaged;** `sync seal` refuses before it writes anything.

### The route the sentence names

Every command below was run. **The files are written beside the repository (`../branch.bundle`), not in it:** a file left in a worktree is a new file for the next `commit --from-worktree`, and the bundle would become part of the project. Copy each file to the other machine's directory by whatever means you already have. Send the laptop's work to the desktop first:

```
laptop$ prikk bundle export --ref heads/main --output ../branch.bundle
exported heads/main
tip block: ef24be70…
…
desktop$ prikk bundle import --input ../branch.bundle
received remotes/heads/main
…
class: no-local-history
desktop$ prikk merge --allow-no-audit --into heads/main --from remotes/heads/main
merged remotes/heads/main into heads/main
baseline block: a5501389…, the newest block both branches reach
shared patches: 2, held by both branches since the baseline: they are part of the baseline the proof starts from, and applied once
parent block: a56e829b…
adopted target block: ef24be70…
adopted patches: 1
…
```

(`bundle import` does not take the work in; the merge does.) Then the other way round, the desktop's work to the laptop, with the second name so that no file is overwritten:

```
desktop$ prikk bundle export --ref heads/main --output ../branch-back.bundle
laptop$ prikk bundle import --input ../branch-back.bundle
laptop$ prikk merge --allow-no-audit --into heads/main --from remotes/heads/main
merged remotes/heads/main into heads/main
baseline block: ef24be70…, the newest block both branches reach
adopted target block: 61dc5cb5…
adopted patches: 1
…
```

Both machines now have the same files, `verify` exits `0` on both, and `sync compare` says `in-sync`; the next commit on each side holds only its own new file. **The merge is needed on each side where that side has work the other lacks.** Where only one machine has new work, the other's merge answers *remotes/heads/main has no patches to adopt since baseline …* and exits `1`: that side already holds everything, and nothing is wrong.

**After it the two hold the same work, but not the same tip,** so the next exchange needs the same again. The next part ends that.

### One tip again

**Since 0.71.0, when both machines have a maintainer key of their own, the shortest way is the merge and one import.** The desktop merges the laptop's work (the merge above) and sends the result; the laptop takes it with `--adopt`:

```
desktop$ prikk bundle export --ref heads/main --with-ref-log --output ../merged.bundle
laptop$ prikk bundle import --input ../merged.bundle --adopt
heads/main: moved to block 930f99bb… (it holds yours: a1e6ad31…), published with your own key as one new state
note: the sender's chain (RefState 9ea43268…) is not published here: heads/main holds every block it names, so no pointer under remotes/heads/main is written
```

A `--with-ref-log` bundle is read by prikk 0.70.0 and later; 0.69.0 and older refuse it (`bundle manifest declares unknown scope tag 1`) and write nothing, which reads like damage and is not. The moved branch itself needs 0.71.0 on the machine that imports.

The merge's block holds the laptop's tip block, so the laptop's `heads/main` moves to it by one state of its own: **both machines are at the same block, with the same files, `verify` exits `0` on both, and no new branch is made.** Working on both at once, then merging on one side and taking the merge on the other, does the same every time; where only one machine worked, the other takes it as before (*advanced by 1 state*). A merge made on both sides at once moves nothing (neither holds the other's); the next day one side works alone and one merge on one side and this import on the other brings them together. **What this does not cure** is a machine with no maintainer key: it cannot sign the one state, and the steps below are for it (and for what the section's older text covers). **A shared place with no key of its own** (a forge that only follows) follows whichever machine's chain it was given first: the machine whose chain it follows takes the other's merge this way and pushes it, and the forge follows; the other machine cannot push to the forge directly while its chain differs (the forge refuses it, as before), and pulls from the forge what the first machine pushed.

If a machine has no key, or you want one **branch with one tip** on both, from the state above (or from the state after `sync`, before the merges: the files are equal there too) it can be done with nothing redone. The laptop makes a new branch from its tip and sends it; the desktop adopts it as its own:

```
laptop$ prikk branch create heads/shared --from heads/main
created branch heads/shared
…
laptop$ prikk bundle export --ref heads/shared --output ../shared.bundle
desktop$ prikk bundle import --input ../shared.bundle --adopt
heads/shared: adopted as a local branch
…
desktop$ prikk branch switch heads/shared
switched from heads/main to heads/shared
files written: 0
files unchanged: 5
files deleted: 0
laptop$ prikk branch switch heads/shared
desktop$ prikk branch close heads/main
laptop$ prikk branch close heads/main
```

Both machines are at the same block of `heads/shared`, with the same files, and `verify` exits `0` on both. **Closing `heads/main` keeps it:** nothing is reclaimed, and `prikk branch reopen heads/main` opens it again. From then on **later work goes across with `bundle import --adopt` alone, with no merge, and the tips stay equal:** one side works, exports `heads/shared`, the other imports it with `--adopt` (*heads/shared: advanced by 1 state*), which writes the new files into the worktree, then the other way round.

**Working on both at once splits them again.** If both machines commit before they exchange, the import with `--adopt` is refused (*not adopted: … both advanced from RefState …, so neither holds the other; the history is kept as remotes/heads/shared*), and the way out it prints, a merge into `heads/shared`, goes through when the two edits do not conflict. Where both machines have a key, the machine that did not merge then takes the merge with `--adopt` (*moved to block …, published with your own key as one new state*, above), and the tips are equal again with nothing else to do. Where one has none, the cure is as above with a new name (`heads/shared-2`): the steps of this section from the laptop's `branch create` on, run again.

### When the two edits conflict

Both machines edit the same line of `a.txt` (`laptop` there, `desktop` here); the desktop has also added `e.txt`. Both seal, and the desktop takes the laptop's bundle:

```
desktop$ prikk merge --allow-no-audit --into heads/main --from remotes/heads/main
error: precondition not met: merge refused: remotes/heads/main is not confluent with heads/main from baseline 3a551646… (outcome: Conflict, reason: pair_conflict). Nothing was written, and `prikk verify` is as it was. `prikk merge` does not resolve a conflict: `prikk diff --from 3a551646… --to heads/main` lists what heads/main changed since the baseline, and `--to remotes/heads/main` what remotes/heads/main did; the guide "Working on More Than One Machine", section "When the two edits conflict", is a route that ends in one branch (written for two machines; with two local branches the steps are the same)
```

Nothing was written, and `verify` exits `0` (the refusal says so since 0.71.0; the baseline is printed in full, shortened here). **`prikk merge` does not resolve a conflict** ([Merge](merge.md#conflicts); [why](../reference/patch-algebra.md#conflict-resolution-is-refused-by-design)); what it does not do is leave you without a way: **one machine's line becomes the common line, and the other machine writes its own work on top of it.** Two edits of different lines of one file are refused too (as `Deferred`, `same_node_text_transform_deferred`), and the same route serves them.

**First, list what the desktop did since the split.** The merge's message names the baseline (the split); `prikk diff` lists the desktop's changes from there:

```
desktop$ prikk diff --from 3a551646… --to heads/main
diff repository: desktop/repo/.prikk
from: block 3a551646…
to: heads/main (block …)
entries: 2
modified a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,4 +1,4 @@
-1
+desktop
 2
 3
 4
added e.txt
--- /dev/null
+++ b/e.txt
@@ -0,0 +1 @@
+e
```

That is what has to be put back: here, `e.txt`, and the text of line 1 that the desktop wants. **Then the route:** the laptop's line is the common one, and the desktop works on top of it. (The files are named as in the sections above, beside the repositories.)

```
laptop$ prikk branch create heads/shared --from heads/main
created branch heads/shared
…
laptop$ prikk bundle export --ref heads/shared --output ../shared.bundle
desktop$ prikk bundle import --input ../shared.bundle --adopt
heads/shared: adopted as a local branch
…
desktop$ prikk branch switch heads/shared
switched from heads/main to heads/shared
files written: 1
files unchanged: 1
files deleted: 1
```

The desktop's worktree is now the laptop's: `a.txt` has the laptop's line, and `e.txt` is gone (it is in `heads/main`, not in `heads/shared`). **The desktop writes the text it wants into `a.txt`, puts `e.txt` back by hand** (recreate it, or read it from the closed side with `prikk cat --path e.txt --ref heads/main --output ../e-from-main.txt` and move the file in), commits, seals, and sends the branch back:

```
desktop$ prikk commit --from-worktree -m "the desktop's work, again"
recorded worktree patch in active WAL
baseline ref: heads/shared
…
operations: 2
desktop$ prikk seal --allow-no-audit
sealed active WAL into block
desktop$ prikk bundle export --ref heads/shared --output ../shared-back.bundle
laptop$ prikk bundle import --input ../shared-back.bundle --adopt
heads/shared: advanced by 1 state, published with your own key
…
laptop$ prikk branch switch heads/shared
switched from heads/main to heads/shared
files written: 2
…
laptop$ prikk branch close heads/main
desktop$ prikk branch close heads/main
```

Both machines have the same files (`a.txt` as the desktop wrote it, `e.txt`), `verify` exits `0` on both, **and the same tip**; later work goes across with `bundle import --adopt` alone, as in the section above. **What it costs:** the desktop's own work since the split is done again on the new branch, under a new patch, by hand (the diff above is the list); the old line stays readable in the closed `heads/main` on each machine. Two things that do **not** work, both run: undoing your own edit and merging (*Deferred*, `sequence_internal_dependency_deferred`), and creating the new branch from the received ref (`branch create heads/shared --from remotes/heads/main` is refused: *this command does not accept received refs*).

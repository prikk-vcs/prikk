# Following One Branch From a Shared Place

Several people (or several machines) can work from **one branch** that lives in a shared place: a shared drive, a forge
such as [planeter](https://github.com/prikk-vcs/planeter), a directory that gets copied. prikk has no network
transport, so the branch travels as a **bundle**, a file, and a repository **adopts** it with `prikk bundle import --adopt`.
That works for a branch the repository **already has**: the new states are added to it, or, when the delivery holds the repository's own tip, the branch moves to the delivery by [one state of its own](#when-the-delivery-holds-your-tip-the-branch-moves-by-one-state-of-its-own).
(`prikk archive import --adopt` publishes the sender's own records, with no key here, for a branch the repository **lacks**; the bundle route does the same
for a bundle made with `--with-ref-log`, for a branch it lacks and for one it holds.)

This page says what the two ways are, who needs a key, what is and is not trusted, when an import will not move the branch and
what to do then, and what to do when an import is stopped half-way.

## Two ways to publish an adopted state

An adopting import of a branch the repository holds adds the bundle's new states to the branch (or, when the bundle holds the branch's tip, moves it by one state of its own: [below](#when-the-delivery-holds-your-tip-the-branch-moves-by-one-state-of-its-own)). It publishes each state in one of two
ways, and **never mixes the two in one import**.

| the bundle | published | the receiver needs |
|---|---|---|
| carries the sender's own signed ref-log records (`prikk bundle export --ref heads/main --with-ref-log --output <file>`) | **unchanged**: the sender's records become the receiver's log, and the output says *published with the sender's records* | **no key of its own**; only the sender's maintainer key adopted |
| carries no records (a plain `bundle export`) | one record per new state, **signed by the receiver's own maintainer key**; the output says *published with your own key* | a maintainer key that can sign here |

The first is how a repository that holds no key (a forge, a mirror, a build machine) follows a branch. The second is
how a maintainer fast-forwards their own repository from a colleague's bundle.

A plain `bundle import` **without** `--adopt` never moves an existing branch: the history lands under `remotes/<ref>`, as it always did.
That is [DC-78 §D4](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-78-HISTORY-EXCHANGE.md)'s rule and it has not
changed; adoption is a separate, explicit act you ask for with `--adopt`.

## A repository that follows without a key

```sh
# the sender (a maintainer, with a key)
prikk bundle export --ref heads/main --with-ref-log --output ../exchange/main.bundle
prikk key status --role maintainer                      # the key id (the line "key id")
prikk key public --role maintainer                      # the public key (the line "public key"); the sender gives you both, out of band

# the follower (no maintainer key of its own)
# create the directory "follower" first (`prikk init` does not create it), go into it, then:
prikk init
prikk trust maintainer add --key-id <id> --public-key <hex>
prikk bundle import --input ../exchange/main.bundle --adopt      # heads/main: adopted as a local branch
```

`--with-ref-log` bundles are read by prikk 0.70.0 and later. 0.69.0 and older refuse one (`bundle manifest declares unknown scope tag 1`) and write nothing; that refusal reads like damage and is not.

Later, a bundle with the sender's newer states, made the same way, is imported with the same command; the branch advances:

```text
heads/main: advanced by 2 states, published with the sender's records
```

For the current branch the files are written in the same act. A branch that already holds the bundle's tip says *nothing to adopt*.

Every state and every record must be signed by a key **this repository has adopted**, and the history must replay.
If one is not, nothing moves; the next section says what you see.

## What this trusts, and what it does not

- **Nothing is re-signed.** Each state and each carried record keeps the maintainer who signed it, and the import says so (*the original signers stay on
  those RefStates and records, and no MAINTAINER key was trusted by this import*). `verify` on the follower names those keys.
- **The follower's adopted set is an admission filter:** it decides what this repository will keep. It is never a trust anchor for anyone else;
  each client checks against its own set. Adopting the sender's key (`trust maintainer add`) is the one trust decision, and it is yours.
- **What a follower cannot know is whether it has the newest state.** A shared place can withhold a newer state or serve an older one
  (freshness), and two followers can be shown two different branches (split view); a repository sees that only when two holders compare. This is
  the transport's to detect, and prikk makes no claim about it. See the [Trust and Threat Model](../reference/trust-threat-model.md).
- **A key that was removed or retired.** If a state was signed by a key that was retired *before* the state, so its retirement point does not reach
  it, it does not count, and the import says so and moves nothing. There is no command that makes it count.

## When an import does not move the branch

An adopting import that cannot advance the branch does **not fail**: it keeps the history under `remotes/<ref>`, moves nothing, and prints the reason and the way on.
The way on depends on whether **this repository has a maintainer key that can sign here** (a key configured, its seed present, and adopted). The commands `prikk merge`, `prikk ref complete`,
`prikk seal` and `prikk branch reopen` sign, so a repository without one is told who does it instead, or plainly that nothing here can.

| what the import says | why | with a key | without a key |
|---|---|---|---|
| *… both advanced from RefState …, so neither holds the other* | both repositories added states after a shared one, and neither tip holds the other | `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` here, then `prikk bundle export --with-ref-log --ref heads/main`. **If the other repository has a maintainer key of its own**, `prikk bundle import --adopt` there moves its `heads/main` to the merge by one state of its own (since 0.71.0; the next section). **Only if it has none**, its maintainer, in a new, empty directory they have created, runs `prikk init`, adopts both keys (`prikk trust maintainer add`), adopts that bundle (`prikk bundle import --adopt`) and works from that repository from then on; their original one cannot follow this one again | **The other maintainer**, in a new, empty directory they have created: `prikk init`, adopts both keys, adopts **this repository's** `--with-ref-log` bundle (`prikk bundle import --adopt`), imports **their own** bundle (`prikk bundle import`), merges there, and sends a `--with-ref-log` bundle, which this repository adopts. Their original repository stays as it is |
| *… is signed by K and this repository has not adopted that key* | the sender's key is not in this repository's set | `prikk trust maintainer add --key-id <id> --public-key <hex>`, then the same import | the same (adopting a key is a trust decision, not a signature) |
| *… the record for RefState … is signed by …* | a carried record's signer is judged like a state's | as above | as above |
| *… which … retired …, and the point does not reach it* | the key was retired before it signed this | nothing makes it count, and a `merge` of it refuses (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`). The import's own sentence gives the way: (1) `prikk branch create heads/<new> --from <point block>`, (2) `prikk branch close` for each ref that holds the stopped work, (3) `prikk diff --from <point block> --to <old tip>`, then commit on the new branch only what you trust | all three of those sign, so **nothing here can**: ask the sender to publish the work again under a key this repository has adopted (for example after `prikk trust maintainer rotate`). **The sender's new key must be adopted here too** (`prikk trust maintainer add --key-id <id> --public-key <hex>`, the public key from the sender; it signs nothing, so a repository with no key of its own can do it); otherwise the new work meets the *signed by K and this repository has not adopted that key* row above |
| *… which … retired …. This repository does not hold … which the point names* or *Nothing the point names and this repository holds reaches it, and `<ref> at <block>` is not held here, so it cannot be ruled out that the point reaches it* (0.71.0) | the key **was retired**, and the repository has the trust record but not (all of) the history the retirement's point names, so *whether the point reaches it* is **not known here**, which is not *no*; nothing is damaged. A retirement names every local branch, so a private branch you are never given is ordinary | (1) a delivery that holds what is not held, imported with `--adopt`: `prikk bundle import --input <file> --adopt` or `prikk archive import <file> --adopt` (from whoever sent you the trust record, or anyone who holds that history); `prikk verify` judges it again with it. (2) **If it is not a branch you are given, or whoever retired the key says so, treat it as signed after the retirement** (the row above) | **the same: no key is needed** |
| *the worktree is not clean* | the adoption would write files over your changes | `prikk worktree-status`; restore or commit those files, then import again | restore those files (`commit` signs); then import again |
| *the active WAL holds unsealed work for heads/main* | queued work for the branch would be left behind | `prikk seal --allow-no-audit --ref heads/main`, then import again (the tip moved, so a merge may follow) | whoever holds a maintainer key seals it here, then import again |
| *heads/main is closed here* | a closed branch is not built on | `prikk branch reopen heads/main`, then import | whoever holds a key reopens it |
| *… shares no RefState with the local …* | unrelated histories | `prikk setup <new-dir>` (it creates the directory), add the sender's key, import there | create a new, empty directory, run `prikk init` in it, add the sender's key, import there (`prikk init <dir>` refuses a directory that does not exist) |

**One advance is refused, and nothing is written:** a delivery that brings an object `prikk verify` would fail (`delivered-history-fails-verify`, exit `1`). What it brings is every Block that the new tip reaches through any of its parents and the branch's own tip does not (the side of a merge included, even when a plain import stored it before), with their Patches and checkpoints. The checks are those of `verify`: a Block whose content does not replay to the state root its signer signed, a checkpoint that does not describe its Block, a merge that names a baseline that is not a common ancestor of its parents, a Patch whose author signature does not verify. The sentence names the object, gives `verify`'s own reason and says that the sender runs `prikk verify` there; no way round it is named, since the delivery is not what its signer signed. What `verify` only warns of (an author key recorded nowhere) does not refuse. **0.71.0: a first adoption of such a history, `archive import --adopt` of a ref new here, and `merge` of a received branch are refused the same way, before anything is written** (0.70.0 adopted a first adoption with a line, and left `verify` failing). The way a backup still comes back is **the same import without `--adopt`**: the history lands as a received branch, `prikk verify` says it as a note (*received history … does not replay*) and exits `0`, and `prikk cat --ref remotes/<ref> --path <file>` or `prikk extract --ref remotes/<ref> <dir>` read its files. `prikk received remove remotes/<ref>` forgets the ref (the note stays, as the objects do; `prikk archive export` leaves them out). Where a local ref, a tag, queued work or a retirement's point reaches such a Block, `verify` fails it as before. A branch whose own history already fails is advanced as before.

Two answers are not refusals. A branch that **already holds the bundle's tip, or a state that contains it**, says *nothing to adopt* and writes no `remotes/` pointer, because
nothing in the bundle is new (and `bundle preview --adopt` of it says the same, once). And an adoption that succeeds removes `remotes/<ref>` when the adopted chain contains its state, or when the branch holds every block the pointer names (it would say nothing the branch does not);
a received pointer that names a block the branch lacks stays, and the output names it. **A delivery replaces a received pointer the branch already holds with no flag** (0.71.0); `--allow-non-fast-forward` is for a pointer that holds work the branch does not, which the refusal says.

### When the delivery holds your tip: the branch moves by one state of its own

*Since 0.71.0.* Two machines each worked, and one of them took the other's work and **merged** it. The merge's block holds the other machine's tip block, so the machine that did not merge can take it: `prikk bundle import --adopt` moves its branch to the merge's block by **one state of its own**, signed with its own maintainer key. The output says so, and `prikk bundle preview --adopt` says it first:

```text
laptop$ prikk bundle import --input ../merged.bundle --adopt
heads/main: moved to block 930f99bb… (it holds yours: a1e6ad31…), published with your own key as one new state
note: the sender's chain (RefState 9ea43268…) is not published here: heads/main holds every block it names, so no pointer under remotes/heads/main is written
…
```

Both machines are then at **the same block**, with the same files, and `verify` exits `0` on both. **The two chains stay two**: each repository's branch is a chain of states, a merge adds a state to the chain of the repository where it is made, and the laptop's chain gained one state of its own for the move. Nothing reconverges the chains, and nothing needs to: every later exchange is again one state of the receiver's own (*moved to block …*) where only one machine worked, a merge on one side and this import on the other where both did, and *nothing to adopt* for a delivery whose tip block you already hold, which writes nothing. **A close is never undone** by it, a delivery that is behind your tip or beside it moves nothing, and **one signature by a key you have not adopted (or one retired before it signed) anywhere in what it brings, a side parent of the merge included, moves nothing**: the import says which and lands the history under `remotes/`, as ever.

**What this does not cure is a repository with no maintainer key.** It cannot sign the one state, so it keeps today's sentence (*… both advanced from RefState …, so neither holds the other*). That is the case of a shared place that only follows (a forge): its maintainer makes a new repository, in a new, empty directory they have created (`prikk init`, then `prikk trust maintainer add` for both keys), adopts a `--with-ref-log` bundle of the branch to keep with `prikk bundle import --adopt`, and works from that repository from then on; the original cannot follow that chain again and stays as it is. If the machine that keeps the shared place has a key and the other has none, the one with the key takes the other's merge and the keyless one follows it; the section *One tip again* of [Working on More Than One Machine](more-than-one-machine.md) walks both.

## An import that was stopped

An adopting import can be stopped (a crash, a killed process, a closed terminal) part-way through publishing. If it was stopped after the branch's pointer moved and before
the log caught up, `prikk verify` says so:

```text
ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG]: authoritative pointer leads committed ref log by one transition; run `prikk ref complete heads/main` (it signs: it needs a maintainer key adopted here); a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again, with that bundle or archive or any `--with-ref-log` bundle that carries the record of the state heads/main's pointer leads the log by
```

- **With a key:** `prikk ref complete heads/main` signs what is missing and finishes it; where the import itself refuses and names it (*`prikk ref complete heads/main` finishes it, then run the import again*), run it, then the same import again writes the files.
- **Without a key:** `ref complete` refuses (it signs and there is no seed). Run **the same import again**, with the same bundle or archive. It finishes the
  publication **from the bundle's record, signing nothing**, then goes on with the rest of the import. (A `prikk archive import --adopt` of an archive
  into a new repository behaves the same way, and its own journal says so: *run the same import again (it resumes)*.)

A real crash adds one step that a test that only kills the process does not show. The killed process leaves **locks**, and the rerun is refused with

```text
error: lock conflict: … lock already exists: <path> -- run `prikk unlock` to list held locks, or `prikk unlock --lock <path>` to clear one …
```

`prikk unlock` lists them. A killed import can leave several (measured: six for one killed import), and each is cleared separately:
`prikk unlock --lock <path> --yes` for each one whose holder `does not appear to be running`, after you have checked that nothing of yours is still running.
Then run the same import again. The order is: **`verify` → `unlock` each → the same import again → `verify`**. When the current branch was
being advanced, the files are written by that rerun too, **whatever point it was stopped at**: where the branch already holds the bundle's tip the import says *nothing to adopt*, and writes the files an earlier run did not write.
If you changed one of those files since, none of the files is written (a publication that was still to finish is finished): the import exits `0`, names the files and says *for each of these files that you changed, keep a copy of your changes elsewhere and put the file back as heads/main holds it (`prikk cat --path <path> --ref heads/main --output <path> --force`; a file moved aside reads as missing, and the next run refuses it, unless heads/main has no such file), then run `prikk branch switch heads/main`*, and your files stay as they are.
A worktree that no stopped run left is not touched by *nothing to adopt*.

## Cost

The **first** adoption of a long branch takes longer than its length would suggest: about three times as long for each doubling, at 500, 1,000 and 2,000 states
(measured on 0.69.0 and on 0.70.0, so it is not new, and it is on the ROADMAP). Advancing a branch that already holds many states is not where the time goes: in a release build,
advancing a branch of 10,000 states by one state took 1.8 s in all, of which the check that the receiver's log agrees with the carried records took 5 ms.

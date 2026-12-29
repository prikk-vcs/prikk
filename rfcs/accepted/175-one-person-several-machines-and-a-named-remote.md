# RFC 175: One person, several machines, and a named remote

**Status.** **ACCEPTED 2026-12-23 by the owner:** *"Yes. Approved. Verify carefully each of them matches my fundamental philosophy."* The build is
0.71.0. **The verification found six places that did not match; the text below is corrected, and §12 lists them.** One of them, §6.1, is a new
behaviour, **approved by the owner separately the same day** (*"Yes. Approved."*). Nothing of the 0.71.0 build is handed off yet.

**`remote` (§6, §13) is carried on in [RFC 176](../proposed/176-prikk-remote.md) (proposed 2026-12-28),** which gathers these rulings and marks what it would change.

**Owner's direction (2026-12-17):** *"not to limit prikk to a local-centric tool … remote communication and data synchronization … migrate and
synchronize keys appropriately, or authenticate signers and authors when migrating local machines."*

**The principle, authorized with the theme:** a secret never travels; continuity is a signed public statement.

## 1. In short

| Part | What the user gets | What changed from the scope's sketch |
|---|---|---|
| **K2a** | a lost machine's AUTHOR key can be retired | also gives a way out to a state that has none today (one id with two recorded keys) |
| **K2b** | a new machine's author is shown as continuing the old one | **both** keys sign, or one person could claim another's work |
| **K3** | one signed trust change works on all of a person's machines | today's statement **cannot**, measured (§2); a new *portable* kind can. No artifact format changes |
| **J** (§6.1) | after both machines worked, one merge brings them back to one tip | found by the verification |
| **R2** | `prikk remote pull` and `prikk remote push`, over the user's own `ssh` | the far side never signs for a pull and is never sent a path on a command line |

**What does not change:** an AUTHOR key confers no authority; nothing is trusted on arrival; prikk links no network crate; a secret stays in
the key directory of the machine that made it.

## 2. What is true today (measured 2026-12-23 on `7548e9d8`)

Scripts and outputs: `.git-exclude/logs/0.70.0-series-3-rfc/`.

1. **A trust statement made on one machine is refused by the other.** Two machines were set up as *Working on More Than One Machine* says,
   each adopting the other's key. Their adopted sets are equal, but each recorded them in its own order, so their trust tips differ. A
   statement signed on the laptop applied there. The desktop refused the same file: *"the statement was made for trust tip 1f0d…, and this
   repository's is 9a4b…"* (exit 1). **Carrying today's statements in artifacts would therefore carry something the receiver must refuse.**
2. **`sync build` needs the sender's maintainer seed; `bundle export` does not** (with and without `--with-ref-log`). A far side that
   answered a pull with `sync build` would have to sign on request.
3. **`bundle import --adopt` already does what a pull must do:** it advanced an existing branch and wrote the worktree (0.70.0, R1).
4. **A bundle carries the whole of one ref's history every time.** In this small case: 2,202 bytes, against 798 for the sync artifact.
5. **OpenSSH 10.6 refuses `-oProxyCommand=true` as a host after `--`** (*"hostname contains invalid characters"*). Without `--` it takes it as an
   option. The protection must not depend on which `ssh` the user has.
6. **An older prikk answers `remote` with** *"unknown command: remote"*, exit 2.
7. **After both machines have worked at the same time once, they never share a tip again.** A merge on one side makes a block that holds both tips, but
   the other side cannot follow it, because `--adopt` follows the chain of ref-states and not the history of blocks. Work still travels: a bundle and a
   `merge` **on each side** gives equal files and `in-sync`, twice in a row. But every later exchange needs another merge, for good.
8. **`sync seal` refuses every later claim in that state,** and its advice ends in `branch create heads/main`, which answers *already exists*.
9. **Taking a fast-forward with `merge` causes the same state** with no concurrent work at all.
10. **A second sender's delivery is refused** while `remotes/heads/main` holds the first one's, even after that one was merged.
11. **An AUTHOR key cannot be retired, and one id with two recorded keys has no way out** (`author_key_index.rs`: *"This state has no way out"*).

## 3. K2a: an AUTHOR key can be retired

**`prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]`.** It reads no seed.

- **The point is now:** the patches reachable from this repository's local refs when it runs. Those stay `sound`. No `--at`: nothing asks for
  an earlier point yet.
- **Any other patch under that key has the outcome `retired`** wherever an author is named (`show`, `status`, `sync pending`, `sync accept`).
  The field is an open set, so this is one new value.
- **`--plan-only` and the run itself count the patches under that key that are here but not on a local branch** (queued, pending, received). Those will read
  `retired`; sealing or merging them first keeps them `sound`.
- **`retired` is shown and never blocks.** `verify` prints nothing for it: a line that no command clears would be noise. A patch written before the loss and delivered after it looks the same as a thief's; prikk cannot
  tell them apart and says so. The maintainer who seals decides, as for every patch. `verify` keeps its exit code: a sealed `retired` patch
  would otherwise be a failure that no command clears.
- **Every command that authors refuses a key retired here,** before it writes anything. The sentence gives both steps: move `author.seed` and
  `author.key-id` away, then `prikk key generate --role author --out <path>`. The second alone refuses, because the files exist (measured). On Windows the
  sentence gives the Windows route.
- **There is no "un-retire".** A key retired by mistake is replaced by a new one, which costs one command. What it signed stays `sound`.
- **One id with two recorded keys:** no released prikk ever made one (0.23.0 brought the record and its check together), so there is no `--public-key`.

**Amended 2026-12-28, after the design round of 0.72.0:**
- **It needs repository format 12,** made only by `prikk format upgrade --to 12`; `init` keeps making 10. Shown by runs: 0.63.0 to 0.71.0 go on saying `sound`.
- **The retirement is a record of the trust chain,** with the local tips as its point. So `trust export` and `trust import` carry it, and an archive does not. The guide's restore and `archive export` say so. An archive that
  carried it could stop the receiver from committing with their own key, because a retired key is refused.
- **It is the key that is retired, not only the id** (review of the build, 2026-12-28). The record carries the public key, and work reads `retired` when the key it verifies against, or the id it names, is retired.
  With the id alone, the same stolen seed under another id read `sound` (run).
- It asks no question, as `trust maintainer retire` asks none. `--plan-only` is where the advice stands that is only true before.

## 3a. Accepted work can be taken back (added 2026-12-28; scope of 0.72.0, approved by the owner the same day)

**`prikk sync unaccept <patch-id>…`** is to `sync accept` what `uncommit` is to `commit`. Accepted work that nobody will seal leaves `sync pending`, and an archive made afterwards does not hold it.

- **It takes back exactly the patches you name, or nothing.** If others must go with them (the same claim, another claim that holds the patch, work that builds on it), it refuses, names them, and prints the whole command.
- **The content stays on this disk,** and in every archive made before. The command says so.
- **Accepting the same work again brings it back,** from the same artifact or from a later one that carries it (the next one of the same branch does). Nothing else does: `archive import` does not.
- Sealed work is refused, and the sentence names the way for it.
- **Its log is never read as empty when it is damaged or missing.** The way out goes in the safe direction: `prikk doctor --unaccept-all` takes back all accepted work that is not sealed and begins a new log. So nothing that was
  taken back returns, and what is still wanted is accepted again.
- It needs format 12 too: an older prikk goes on listing the work and putting it into archives (run). **One step for both.**

## 4. K2b: a new key continues an old one

1. On the new machine: `prikk trust author continue --from <old public key> --out request`. It is signed by the **new** AUTHOR key.
2. On the old machine: `prikk trust author continue --confirm request --out statement`. It prints both keys, and signs with the **old** AUTHOR key.
3. In any repository: `prikk trust author apply statement`. It reads no seed.

After that, a patch by the new key reads `author ed25519-B (sound), continuing ed25519-A`.

- **Both signatures are required.** With the old key's alone, anyone could declare that *your* key continues theirs, and your patches would
  carry their name.
- **It names no repository,** since it is a fact about two keys. Replaying it changes nothing, and it confers nothing. It does publish that two
  keys are one person; the guide says so.
- **A statement by a key already retired here is refused.** One applied earlier stays, and is shown with the retirement.
- **Only the direct link is shown,** never a chain worked out from several.
- **If the old machine is already lost, there is no statement.** The way on is the comparison of public keys that 0.70.0 added, and the guide
  already describes it.

## 5. K3: one trust change for all of a person's machines

**A portable statement: `prikk trust statement add|retire … --portable --in-history BLOCK --out FILE`.** It is signed like today's, but names no trust tip.

**Why today's kind names the tip:** so that an old statement cannot be replayed into a later state. Two rules give the same protection
without it:

- **`add` is refused if this repository's trust record has held that key and holds it no longer.** An old `add` cannot bring back a retired or removed
  key; the sentence names the local `trust maintainer add`, which is a fresh decision. **If the key is adopted already, there is nothing to do** (exit 0).
- **`retire` only ever moves a key's point earlier** (0.69.0's rule). Replaying one changes nothing.

`remove` and `rotate` have no portable form: `remove` can be undone, and `rotate` is an `add` and a `retire`.

The other checks stay: the signer is adopted here and not retired, and a local ref holds the block. `trust apply` takes both kinds, reads no
seed, prints what it will change, and gains `--plan-only`.

- **What it reaches is wider, and is said when it is made:** every repository that adopts the signer and holds the block. Today's kind stays
  the default.
- **A thief who holds a maintainer seed can sign one too,** and it would fit every machine where that key is not retired yet. So nothing applies it but a
  person, and the guide says: after a loss, retire on every machine first, then apply anything.
- **Answered 2026-12-24: only with `--portable`; without it, a refusal that names the flag.** (planeter runs no `trust apply` today; the next point was our reading.)
- **planeter's forge runs `trust apply` on what users deliver,** so it would meet the new kind. It is asked before the build whether it wants it; if not,
  `trust apply` takes a portable statement only with `--portable`.
- **How it travels:** as its own small file, or over R2. **Sync, bundle and archive formats do not change.** The scope sketched a section inside
  each artifact; that would be three format changes to save one file.
- **Open, for the build's design round:** a retirement's point also records ref-states and tags, and those differ between machines. The round
  must measure what a portable `retire` keeps verifying on the second machine. If the answer is not *everything it held before*, `retire`
  stays local and only `add` is portable.

## 6. R2: a named remote over `ssh`

```
prikk remote add <name> <host>:<path>      prikk remote list      prikk remote remove <name>
prikk remote pull <name> [<ref>]           prikk remote push <name> [<ref>]
```

**The word is `remote`, not `sync`.** `sync` exchanges patches that the receiver seals into blocks of its own. This advances a branch to the same
blocks. One word for both would confuse.

### What each does

- **`pull`** is `bundle export` on the far side and `bundle import --adopt` here. The far side reads no seed and changes no branch. If the branches
  have diverged, the history lands beside the branch and the output names `merge`. With no `<ref>`, both commands take the current branch and print its
  name.
- **`push`** is `bundle export` here and an import there:
  - **a far repository with a signing key of its own** receives the history beside its branch, as a plain import does. A push never moves a
    branch, or changes files, on a machine where somebody works. **The person there takes it with `prikk received adopt remotes/heads/main`:** the same
    decision as `bundle import --adopt`, over history that is already here. It is a new command, because `merge` would make a block of its own (§2.9);
  - **a far repository with no signing key** (a server) advances by the ref-log records the bundle carries, by the rules of
    `bundle import --adopt`. The pusher's key must be adopted there. **This half is built only if its design round shows how work goes on after two people pushed
    at the same time.** Today the only way is a new repository, and that is not acceptable for a server. §6.1 does not solve it: it needs a key that signs.
- **`pull` also lists the far side's portable statements that would change something here.** It applies none and stores none, and it names the
  command that does: `prikk trust apply --from <name> <statement id>`.
- **Only what is missing is sent.** The receiver names the tips it holds, and the sender leaves out what those reach. The receiver checks that the
  result is complete before its first write.

- **A received pointer is replaced without a flag when the local branch already holds everything it names.** Nothing is lost, and a second remote is no longer
  refused after the first was taken. Otherwise it is refused as today, and the sentence names the ways out: adopt or merge it, or `received remove`.

### 6.1 J: a branch follows a merge that holds it (approved 2026-12-23)

**The rule:** in a repository with its own signing key, an adopting import (so `pull` and `received adopt` too) also moves the branch when **the delivered tip
has the local tip among its ancestors**, and every new block is signed by an adopted key. The repository publishes one ref-state of its own, after its own last one.

- **Nothing can be lost:** the branch's whole history is inside what it moves to.
- **Nothing is trusted that was not:** the same judgement of every new block as today.
- **What the user gets:** both machines work, one of them merges, the other pulls, and they are at the same tip. Without it, §2.7 is what `remote pull` would give
  its users after their first busy day.
- **The design round must show** what an older prikk's `verify` says of such a branch, that no format step is needed, and what a retired key's point does to it. If any
  answer is bad, it comes back to the owner.

### Which program runs, and how

- **`ssh`, found on `PATH`, absolute entries only.** An empty or relative entry is skipped, so a file named `ssh` in a worktree is never run. The
  repository cannot name another program or add an option.
- **It is started directly, with no shell here:** `ssh -T -a -x -o ClearAllForwardings=yes -- <host> prikk remote serve --stdio`. The user's own `ssh`
  configuration decides port, identity and host keys. prikk never sees a passphrase.
- **The far side does have a shell,** because `ssh` hands the command to the login shell. So the command is a constant, and **the path is sent
  over standard input, never on the command line.** There is nothing to quote and nothing to inject.
- **The host** is letters, digits and `. _ - @ : [ ] %`, and cannot start with `-`, either as a whole or after `@`. It is checked at `add`
  **and again at use**, because the stored file may have been written by someone else.
- **If the far side has no `prikk` on its non-interactive `PATH`** (common), `remote add --program <path>` names it: letters, digits and `/ . _ + -` only,
  not starting with `-`.
- **For a server:** `prikk remote serve --stdio --only <path>` in the key's forced command serves that one repository and refuses any other.

### What is stored

One entry per remote in `.prikk/config`: host, path and program. No secret is stored. `remote remove` deletes the entry and nothing else. It never travels in a
bundle, an archive or a sync artifact.

### What the far side may do to us

It is untrusted input, as a file is:

- every length is bounded, and `incoming.max-object-bytes` applies;
- its messages are printed with control characters made visible;
- the two sides take turns, so neither can wait for ever on a full pipe;
- the first line names the protocol version. Text from a login script before it is refused, with a sentence that names that cause.

### When the connection drops

| When | What is left | Way on |
|---|---|---|
| before the whole delivery has arrived | one temporary file, never read; the next pull or push clears it | run it again |
| during the receiver's import | the unfinished import that `bundle import` already handles | run it again |
| after the import, before the answer | the work is done, and the sender does not know | run it again: *already at this tip* |

The receiver imports only after the last byte has arrived and been checked. A closed standard output or error does not stop it (0.70.0, Series 4.1).

## 7. What an older prikk does

| New thing | An older prikk |
|---|---|
| author retirements and continuity | they live in a new file in `trust/`. **It must refuse the repository,** or it would call a retired author `sound`: one format step |
| a portable statement file | refuses it by its version |
| a chain that holds an applied portable statement | refuses the repository by the same format step |
| a far side without `remote` | answers *unknown command*; prikk here says that the far prikk is too old, and names the version needed |
| bundle, sync and archive files | unchanged |

**One format step for all of it, not three, and never by itself.** As format 11 did (0.69.0): `prikk format upgrade --to 12` makes it, and a command that needs it is
refused before any write and names it. New repositories stay at format 10. Otherwise a retirement would silently lock out the same person's older prikk.

## 8. The controls: each must be able to fail

| Claim | The control |
|---|---|
| a retired author's new patch is never `sound` | the same patch before and after the retirement; and by a second route, `sync` and `bundle` |
| nobody claims another's key | a continuity statement with one signature, and with each signature replaced |
| no replay brings a key back | a portable `add` after `retire`, and after `remove` |
| one statement, two machines | §2's script: refused today, applied by both afterwards |
| no option and no shell | hosts and paths that start with `-`, or hold a quote, a newline, `;` or `$( )`; and a config file edited by hand |
| a program in the worktree is not run | `PATH` with `.` and with an empty entry, and a file named `ssh` there |
| the far side signs nothing for a pull | a far repository whose seed is unreadable |
| a push does not touch a person's branch or files | a far repository with a key: refs and worktree byte-identical |
| two machines meet again | both work, one merges, the other pulls: equal tips; and the same twice; and red without §6.1 |
| a push is taken with one command | push, `received adopt`: equal tips, no new block |
| two remotes | the second arrives after the first was taken |
| a dropped connection has a way on | a cut at every message, on both sides, then the same command again |
| a hostile far side is bounded | an endless stream, a huge length, an early close, terminal escapes |

**All of it runs in CI without a server:** a stand-in `ssh` on `PATH` records its arguments and starts `serve` locally. One job uses a real `sshd`
on Linux. **Windows and macOS are measured, not assumed.**

## 9. The order in 0.71.0

**Changed 2026-12-29 (owner: *"Yes. Approved."*): 0.73.0 is step 1 alone, and `prikk remote` is 0.74.0.** Where a line below says that `remote`, `push` or the cure of the server with no key comes in 0.73.0, read 0.74.0.
**Changed 2026-12-29 (owner: *"Approved."*, the scope of 0.73.0): an advance never leaves out work.** An adopting import moves a branch only to a state whose block is the branch's block or has it among its ancestors; else the delivery is kept beside, and `merge` is the way on. With `received adopt` (§6) it is step 1 of 0.73.0, built under this RFC, because it needs nothing of `remote`. K3 is not built until somebody asks. The later steps wait for RFC 176 to be accepted.
**Changed 2026-12-28 (owner: *"Yes. Approved."*, the scope of 0.72.0): 0.72.0 builds K2a alone. K3 is weighed again with `remote pull` in 0.73.0: without it, a statement carried to each machine saves nothing over one command on each. K2b is built when somebody asks; this replaces ruling 4 of §11.**
**Changed 2026-12-24 (owner: *"Yes. Approved."*, the scope of 0.71.0):** 0.71.0 builds J and the received pointer's rule (the first half of 3); 0.72.0 the keys (1, 2 and 5, one format step); 0.73.0 `remote` (4) with `received adopt`.
**Decided 2026-12-26 (owner: *"Yes. Approved."*): §6.1 is built as it stands, in 0.71.0, for `bundle import --adopt`. The server with no key is cured in 0.73.0, with `push`: the sender signs, for what it delivers, ref-states that follow the one the server holds.** Until then:
**And §6.1 is open again for its design round:** it does not cure two people and a server with no key (measured on 0.70.0). `rfcs/handoffs/175-one-person-several-machines/0.71.0-series-4-meet-again-design-round-handoff-v1.md`.

1. **K2a**, with the format step: it closes the gap the guide states today.
2. **K3**, starting with the measurement in §5.
3. **J, `received adopt` and the received pointer's rule** (§6, §6.1): useful with files alone, and the ground R2 stands on.
4. **R2 pull**, then **R2 push** to a machine with its own key, each reviewed on its own. Push to a server only after its design round.
5. **K2b**, last: it is the only part that adds a label and removes no risk.
6. The guide is rewritten around the new commands, every command run.

## 10. Not in it

- **An HTTP transport:** a dependency decision, after R2 has shown the shape.
- **A push that moves the branch on a machine where somebody works.** They run `merge` themselves.
- **Fetching on a timer, or anything that runs without being asked.**
- **OpenPGP inside prikk, copying seeds as the recommended route, a quorum of maintainers, agent or hardware signing:** as ruled with the theme.

## 11. The owner's ruling (2026-12-23)

*"Yes. Approved. Verify carefully each of them matches my fundamental philosophy."* It covers these four:

1. A `retired` author's patch is shown and never refused (§3).
2. A push to a machine with its own key lands beside the branch (§6).
3. The commands are `prikk remote …`, not `prikk sync …` (§6).
4. K2b is kept, and built last (§4, §9).

## 12. The verification: what held, and what did not

Each way forward the RFC named was run on `7548e9d8` (`arch-verify-*`, `arch-sync-*` and `arch-both-worked-by-bundle` in the log directory).

| Ruling | Result |
|---|---|
| 1. shown, never refused | **holds.** Corrected: it named `key generate`, which refuses while the old files exist; and the retirement now counts work that would read `retired` |
| 2. a push lands beside | **holds in what it protects.** Corrected: *"takes it with one command"* was false. `merge` made a new block, and the two machines never met again. `received adopt` is that command |
| 3. `remote`, not `sync` | **holds.** Corrected: a second remote would have been refused after the first |
| 4. continuity, last | **holds.** Nothing to correct |

**And three outside the four rulings:** a format step that would have happened by itself (§7); a portable `add` that refused where nothing was wrong (§5); and
the larger one, §2.7: `pull` stood on ground that does not hold once both machines work. §6.1 is the answer, and the owner approved it on 2026-12-23 (*"Yes. Approved."*).

## 13. Corrections to §6 after the external review (2026-12-24)

From the external architect's reply 100 §4, measured there with OpenSSH 10.6 on Linux. The bracket case was run again by the architect. **Each makes the rule narrower; none changes what a user can do.** Where §6 differs, this section holds.

- **The stored host, and what reaches `ssh`, hold no `[` or `]`.** Brackets are only how `remote add` tells an IPv6 address from the path, and are removed before the host is
  stored. In a `ProxyCommand` or `Match exec` of the user's own configuration, `%h` passes through a shell, and there `[-]oX[%-z]y` became `-oX=y`, from a file of that name in the
  worktree. `ssh` does not take a bracketed address anyway.
- **`ssh` is started in a directory whose file names no delivery chose,** not in the worktree. A second layer for the same case.
- **ASCII** letters and digits. No part starts with `-` after **any** `@`. An empty user or host is refused. `%` at most once, after an address, followed by letters and digits. `/` never.
- **`--program .` is refused** (the far shell would read a file named `remote`).
- **Options that stop the protocol** are set on the command line: `RemoteCommand=none`, `SessionType`, `StdinNull`, `ForkAfterAuthentication`. The design round says what an older `ssh` does with each, and what `ControlPersist` does with a real `sshd`.
- **Windows:** only `ssh.exe`, never a `.bat` or `.cmd`. What `cmd.exe` does with `%` in a `ProxyCommand` is measured there.
- **The far side's standard error** has its control characters made visible too, where prikk passes it on.
- **Before `remote pull`:** the bit-flip sweep of a delivery (`probe67`, and the same into an empty repository and a diverged one) ends with no case where the import succeeds and `verify` fails.

# An Author Proposes, the Receiving Maintainer Seals

This guide is for the case where **one person or process writes changes** and **another person decides what enters their repository**: an author on one machine, a maintainer on another. The author's repository is the author's own. The maintainer's repository is the maintainer's own. What moves between them is a file, and **the maintainer seals what they accept under their own key.**

Every command below was run on a release build of the code this page describes, with test keys in two separate home directories. The output shown is that run's, with the machine's scratch path taken off and each claim, patch and block id of 64 hex characters cut to its first eight followed by `…` (the commands print them whole; a `…` alone stands for lines left out). For what a seal is and what each key does, see [Security and Signing Setup](security-setup.md); for the commands used here, see [Sync](sync.md).

## The shape, in one paragraph

The author repository **seals under its own maintainer key**, a key made for that repository alone and adopted nowhere else. The author runs `sync build` and sends the file. The maintainer runs `sync accept` (which reads no seed), **reviews what is pending**, and runs `sync seal --claims`, which **re-seals under the maintainer's own key**. The author's seal reads **`Unverifiable`** on the maintainer's side, because the maintainer never adopted the author's key. **That is the expected answer, and it is the point:** the maintainer's repository trusts only the maintainer's key.

## The rules

1. **Never run a command that reads your maintainer seed in a repository someone else wrote or handed you.** **Every command that seals or signs a publication reads it**, for example `seal`, `merge`, `branch create`, `branch close`, `tag create`, `sync build`, `sync seal`, `sync adopt-tag`, `bundle import --adopt` and `ref complete` (its `--plan-only` reads no seed; the real run does; `bundle import --adopt` of a bundle made with `--with-ref-log` publishes the sender's own records and reads no seed, see [Following One Branch From a Shared Place](shared-branch.md)); what they write is signed by your key. A repository's trust policy is whatever its writer wrote: it can adopt your *public* key (a public key is public) and then your `seal` or `sync build` there lends your key to everything that repository holds. Receive another person's work by **`sync accept` into your own repository**, never by opening theirs.
2. **Never run `prikk setup` for an author repository in the receiving maintainer's key directory without both seed-out flags.** Without them `setup` reuses the keys already there (it says `reusing the maintainer key <id> from <dir>` and `using your keys in <dir>`) and adopts **the maintainer's own key** in the author repository: the author's seal is then the maintainer's. See [If the two must share an account](#if-the-two-must-share-an-account).
3. **The separation between an author's machine and a maintainer's is an operating-system boundary, not a prikk check.** Another account, another machine or a container keeps the author's process from reading the maintainer's seed. **A process of the same account can read every seed of that account** (a seed file is mode `0600`: private to the account, not to the processes in it). `prikk key status` tells you which key is in effect; it does not make a boundary.
4. **The bundle route is not for proposals.** `bundle import` lands what it receives under `remotes/` and never seals it; `bundle import --adopt` lands nothing for a key the receiver has not adopted. See [Why not a bundle](#why-not-a-bundle).

**A machine that holds an author key and no maintainer key** can commit and queue, and nothing else: every command that signs a publication refuses, and the refusal says what the first step is. The sentence is the same for an author-only machine and for a maintainer who deleted both maintainer files, because both are in the same state, and it is shown only in that state (a named `PRIKK_MAINTAINER_SEED_FILE` that is missing, or no author key either, do not get it):

```
$ prikk seal --allow-no-audit
error: maintainer signing is required: no seed at home-author/.config/prikk/maintainer.seed. Create one with `prikk key generate --out home-author/.config/prikk/maintainer.seed`, run `prikk setup` in a new project directory, or set PRIKK_MAINTAINER_SEED_FILE to an existing seed file; this machine holds an author key and no maintainer key: to make one for this repository, run `prikk key generate --role maintainer --out <path>`, then the `prikk trust maintainer add` line it prints, then set PRIKK_MAINTAINER_SEED_FILE to <path>
```

`prikk key generate --out <path> --role maintainer` prints exactly those steps (the trust line, and the `export` of the variable); `--role author` prints the author's (an author key needs no trust step).

## 1. The author's repository, with its own keys

The author makes the repository **with both seed-out flags**, into a directory that **already exists** (prikk does not create the directory a secret lives in, and refuses before writing anything if it is missing or not writable):

```
$ prikk setup author-repo --author-seed-out keys/author.seed --maintainer-seed-out keys/maintainer.seed
initialized Prikk repository at author-repo/.prikk
trusted maintainer key: ed25519-7acc9f06da8228d9
adopted maintainer keys: 1

set these before committing:
  # author key id: ed25519-3b6f02756e8ea186
  export PRIKK_AUTHOR_SEED_FILE="keys/author.seed"
  # maintainer key id: ed25519-7acc9f06da8228d9
  export PRIKK_MAINTAINER_SEED_FILE="keys/maintainer.seed"

next steps:
  prikk commit -m "<message>"
  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
```

The repository adopted **only** the key it just made. Export the two lines it printed. Then ask `key status` which key is in effect in this repository, and whether it is the one the repository adopted:

```
$ prikk key status author-repo --role maintainer
role: maintainer
source: seed-file-override
path: keys/maintainer.seed
usable: true
key id: ed25519-7acc9f06da8228d9 (key-file keys/maintainer.seed.key-id)
public key: 7acc9f06da8228d91e66413644d6c9e1c62d25b2ba05f9bceb5a0e5bfa271a23
binding: matches
```

**`binding: matches`** is the witness: the key in effect is the one this repository adopted. Without the exports, `key status` reads the default key directory instead: on the author's own machine, which holds no maintainer key there, `usable: false`, `reason: missing` and `binding: <not computed>`; on a shared account, `binding: not-adopted` (see the last section). Either way a `seal` refuses.

The author works and seals as usual:

```
$ prikk commit -m "add the first page"
recorded worktree patch in active WAL
…
$ prikk seal --allow-no-audit
sealed active WAL into block
patches: 1
block id: 0cb9841a347ec690c485fe1757d1ed2edd154dc0075255db0f0459a8a46922c2
…
```

## 2. The exchange

The maintainer says what they hold, the author builds what is missing, the maintainer accepts it. Two files cross between the machines (`have.bin` and `proposal.bin`); the third (`claims.txt`) is written and read on the maintainer's side. None of them carries a secret (a sync artifact carries repository content **in the clear**: move it over a channel you trust).

```
maintainer$ prikk sync have heads/main --output ../exchange/have.bin
have-list for heads/main
wrote ../exchange/have.bin

author$ prikk sync build heads/main --have ../exchange/have.bin --output ../exchange/proposal.bin
built sync artifact for heads/main
delta patches: 2
claims: 2
tags: 0
blobs: 2 | author key material: 1
wrote ../exchange/proposal.bin
note: this artifact contains repository content in the clear -- prikk does not encrypt it; move it only over a channel you trust

maintainer$ prikk sync accept ../exchange/proposal.bin --claims-out ../exchange/claims.txt
accepted sync artifact
patches: 2
blobs: 2
claims: 2
tags: 0
new objects: 6
author key material: 1 recorded (continuity only, not a trust decision)
  claim 666b27f8…: Unverifiable (ed25519-7acc9f06da8228d9 not adopted here -- its order is unattributed)
  claim 188780f2…: Unverifiable (ed25519-7acc9f06da8228d9 not adopted here -- its order is unattributed)
wrote claim ids to ../exchange/claims.txt
what it brought is in this repository's store from now on, sealed or not, and no command removes it: `prikk sync pending` lists what is accepted and not yet sealed, and `prikk archive export` leaves out of a copy what nothing reaches
```

**Each claim reads `Unverifiable`, naming the author repository's key.** That is the author's seal, **recorded and not trusted**. Nothing is sealed in the maintainer's repository yet: `sync accept` reads no seed and writes no block.

## 3. The review

Before sealing, the maintainer sees **every pending patch**, what it does, and the files it would produce. None of these commands reads a seed.

```
maintainer$ prikk sync pending
pending (accepted, unsealed) patches: 2
  b7ab0df9d0a9bd5d7c15e4499067064b19c5f22963173117c5e85929a6489b61
  d822cd37dea32c47c95cfb93ea3a111220ef567c6dd698b0faf76ede6a4dfba4
```

The text is the header and one patch id per line, and nothing else: **the author key a patch's signature names is in `show <patch>` (an `author` line, which also gives the public key recorded for that id) and in `sync pending --format json` (`patches[].author`, with `public_key`).** Read it with care: **`sound` means the signature verifies against the key material recorded for that key id** — and for a patch that arrived in a delivery, that material came with the delivery (`author key material: 1 recorded (continuity only, not a trust decision)`), so `sound` says the patch is consistently signed by *that key*, not that the key belongs to the person you expect. **`unverifiable` is the ordinary state of a patch whose key this repository holds no material for** (the line says *key not recorded here*), and says nothing against it; `invalid` would be an alarm. **To check an author out of band, compare the printed key, all 64 digits, with `prikk key public --role author` on the author's machine**; `prikk trust author list` shows every key this repository has recorded. The same object is `author` in `sync pending --format json`, `show --format json` and, for a queued commit, `status --format json`; `show <patch>` prints it as a line.

`sync pending --format json` carries, for each patch, the claims that name it and **each claim's own signature outcome** (`unverifiable` here). **`invalid` would be an alarm** (a claim whose signature does not verify), not the expected answer.

```
maintainer$ prikk show b7ab0df9d0a9bd5d7c15e4499067064b19c5f22963173117c5e85929a6489b61
patches: 1

patch b7ab0df9…
author ed25519-163897bbdd6be6f9 (sound), key 163897bbdd6be6f9…
resolved through claim: 188780f2…
  operation 1: edit-text
    path: a.txt
    old:

    new:
a second change
```

`show` prints each operation, its paths and its content. To read the **files** a claim leads to, extract them somewhere harmless:

```
maintainer$ prikk extract --claim 666b27f8… ../exchange/first-claim-files
extract repository: receiver-repo/.prikk
claim: 666b27f8…
target block: 0cb9841a347ec690c485fe1757d1ed2edd154dc0075255db0f0459a8a46922c2
claim parent block: <none>
chain: 1 link(s), root to foot
  link 1: claim 666b27f8… (unverifiable)
unverified: at least one link's MAINTAINER signature names a key this repository has not adopted
output directory: ../exchange/first-claim-files
provisional: yes -- no trusted checkpoint was in reach: every file was replayed from the start of history. The files match that history. `prikk verify` checks the history and records checkpoints, so a later read near this point replays less
files written: 2
total content bytes: 2
largest file: 2 bytes
```

And `prikk verify` on the maintainer's repository, which at this point still holds only what `sync accept` stored: `object items: 6 scanned, 0 failed`, **`unverifiable author signatures: 0`** (no patch signature was left unchecked), exit 0.

**Which author key signed a patch** is printed by `show` (above), with the public key recorded for it, and in `sync pending --format json` and `status --format json` for a queued commit; `sync accept --format json` gives it for each carried patch (`author_signatures[].signature.public_key`). `sync accept` also prints a **count** (`author key material: 1 recorded (continuity only, not a trust decision)`), and `log` does not print the key id. **An author key is continuity, never a trust decision:** the maintainer decides what to seal by reading the patch, not by the key's word.

**If you do not want it,** `prikk sync pending` lists what is accepted and not yet sealed, and `prikk sync unaccept <patch-id>...` takes it back (repository format 12; [Sync](sync.md#taking-accepted-work-back) says what it does). It stays on this disk, and it comes back if you accept an artifact that carries it.

## 4. The seal

When the maintainer has read what they accept, they seal **under their own key**:

```
maintainer$ prikk sync seal heads/main --claims ../exchange/claims.txt
claim 666b27f8…: sealed 1 patch(es) into heads/main
  block id: 0cb9841a347ec690c485fe1757d1ed2edd154dc0075255db0f0459a8a46922c2
  heads/main RefState: a541dc7159fe1bf96ffa2185f1fee0107af6475501f022542e8987bfd8db515f
  claim signature: Unverifiable (ed25519-7acc9f06da8228d9 not adopted here)
claim 188780f2…: sealed 1 patch(es) into heads/main
  block id: 77773c5c230835719ca337750031f26bfe6d73f96cfe4c21f9a88b6643af20dd
  …
  claim signature: Unverifiable (ed25519-7acc9f06da8228d9 not adopted here)
materialized into the worktree: files written: 2, unchanged: 0, deleted: 0
```

The block ids equal the author's: the same patches, the same parents, the same block. **The signature on the block is the maintainer's.** `prikk verify` now reads `publication trust issues: 0`, and the sealed blocks are signed by the maintainer's key alone:

```
sealed-block 0cb9841a…: ed25519-9eac5f0e1caf5c6e
sealed-block 77773c5c…: ed25519-9eac5f0e1caf5c6e
```

`sync seal` is the only step on the maintainer's side that reads the maintainer's seed, and it reads it **in the maintainer's own repository**, over patches that repository accepted and the maintainer reviewed.

## Why not a bundle

A bundle is one ref's history with its signatures. `bundle import` **never seals a patch**: without `--adopt` it lands the history under `remotes/`, as received and untrusted.

```
maintainer$ prikk bundle import --input ../exchange/proposal.bundle --adopt
received remotes/heads/main
not adopted: RefState b1c54a36… is signed by ed25519-7acc9f06da8228d9 and this repository has not adopted that key; adopt it with `prikk trust maintainer add --key-id <id> --public-key <hex>` (…)
…
note: no local ref was created or advanced, and no MAINTAINER key was trusted; …
maintainer$ prikk log
history: <empty>
maintainer$ prikk verify
…
publication trust issues: 0
received history signed by unadopted keys: 4
received-unadopted [PRIKK-TRUST-RECEIVED-UNADOPTED]: received history signed by ed25519-7acc9f06da8228d9, which this repository has not adopted, is not verified (…)
…
```

`--adopt` lands a branch only if the key that signed it is **already adopted**; for a proposal it is not, so nothing lands, and `verify` reports the received history as signed by an unadopted key (information, exit 0: it is reachable from `remotes/` only) until the maintainer adopts the author's key (a trust decision the proposal flow exists to avoid). **Use `sync build` and `sync accept`.**

## If the two must share an account

Same-account separation is the weakest the guidance allows: a process of the account can read every seed in it. If you must, keep the author's keys in **their own directory** and make the repository with both seed-out flags (§1). Two things to know:

- `setup` **without** the flags **reuses the key directory's keys** and adopts the maintainer's own key in the new repository:

  ```
  $ prikk setup shared-account-author-repo
  initialized Prikk repository at shared-account-author-repo/.prikk
  reusing the maintainer key ed25519-9eac5f0e1caf5c6e from home-receiver/.config/prikk
  trusted maintainer key: ed25519-9eac5f0e1caf5c6e
  adopted maintainer keys: 1

  using your keys in home-receiver/.config/prikk
  every new shell finds them -- nothing to export

  next steps:
    prikk commit -m "<message>"
    prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
  ```

  The author's seal in that repository **is** the maintainer's seal. Do not use this for an author repository.
- A shell **without** the exports reads the maintainer's key from the default key directory, and the repository (which adopted only its own key) **refuses to seal under it**, with `key status` as the witness:

  ```
  $ prikk seal --allow-no-audit
  error: precondition not met: maintainer signer key id ed25519-9eac5f0e1caf5c6e is not trusted by policy; run `prikk trust maintainer add --key-id ed25519-9eac5f0e1caf5c6e --public-key <hex>` for it, or export a key id this repository already trusts (adopted here: ed25519-7acc9f06da8228d9)
  $ prikk key status --role maintainer
  source: key-directory
  key id: ed25519-9eac5f0e1caf5c6e (key-file home-receiver/.config/prikk/maintainer.key-id)
  binding: not-adopted
  adopted here: ed25519-7acc9f06da8228d9
  ```

  **Do not follow the sentence's first suggestion** (`trust maintainer add` for that key): it adopts the maintainer's key in the author repository, which is exactly what the rules above forbid. Export the two lines `setup` printed instead, and `key status` reads `binding: matches`.

## Changing a repository's trust

How a repository's adopted keys change — adding, removing, retiring a key from a recorded point, rotating one, and a change signed beforehand on another machine — is in [Trust and Threat Model](../reference/trust-threat-model.md#the-trust-chain-formats-9-to-12). Nothing on this page depends on it.

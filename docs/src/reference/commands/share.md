# Commands: Share with others

## `bundle`

```sh
prikk bundle export --ref REF --output <file> [--force] [--with-ref-log]
prikk bundle import --input <file> [--adopt] [--max-object-bytes N] [--allow-non-fast-forward] [--format json]
prikk bundle preview --input <file> [--ref REF] [--adopt] [--max-object-bytes N] [--allow-non-fast-forward] [--format json]
prikk bundle verify --input <file> [--max-object-bytes N] [--format json]
```

A bundle is one ref's history in one file. `export` writes it, `verify` checks it, `preview` says what an import would do, and `import` takes it in, as received history or, with `--adopt`, as a local branch.

### What `bundle` does

#### `bundle export`

`export` writes one ref's closure and no other ref. The manifest in the file names the repository format, the version of prikk and the scope. `export` and `verify` print them.

`--with-ref-log` carries the sender's own signed ref-log records, one for each state of the branch. The manifest then names the scope `single-ref-with-ref-log`, and the records travel after the objects in the same list. Without the flag the scope is `single-ref`. `--with-ref-log` is for a branch only. prikk 0.69.0 and older refuse a `--with-ref-log` bundle outright (`bundle manifest declares unknown scope tag 1`) and write nothing; that refusal reads like damage and is not.

#### What a ref reaches

`bundle verify`, `bundle preview` and `bundle import` (plain or `--adopt`) refuse a bundle that carries an object its own ref does not reach, or a block or ref-state with no maintainer signature, before the first write. Every bundle `bundle export` makes passes. A ref reaches:

- the ref-states of its chain, and the attestations each requires;
- a tag and its block;
- the blocks of its history (parents and a merge's baseline), each block's patches, and the blobs the patches name;
- a checkpoint's blob, and the content blobs its manifest names.

Where the walk meets an object the bundle leaves out and this repository holds, it goes on through that one.

#### The declared format

A bundle declares its sending repository's format, and the receiver checks it. Every bundle from a repository of format 8 or later declares 8 ([Bundle Format Transitions](../release-compatibility.md#bundle-format-transitions)). A bundle from a repository of format 6 or 7 is received by every format. `bundle verify` has no receiving repository, so it checks only that the number is one this build knows. The refusals of a format are under *What `bundle` refuses*.

#### The class of a delivery

`bundle import` classifies a delivery against the received pointer it would replace. `bundle preview` classifies it against that pointer and against the local branch. The classes are:

| class | meaning |
|---|---|
| `no-local-history` | nothing to compare against |
| `already-at-tip` | identical to what is already there |
| `rollback` | the delivery is older than what is already there |
| `fast-forward` | the delivery extends what is already there |
| `diverged` | both sides moved since a shared point |
| `does-not-connect` | no shared history at all |

`ref state chain` is `extends`, `older` or `unrelated`: how the delivery's own publication history relates to the pointer it would replace. It can disagree with the class: a `fast-forward` by content can still be `older` in its own publication history.

#### `bundle import`

A plain import stores the delivery as an untrusted received pointer, `remotes/<ref>`. It creates and moves no local branch and trusts no key. A plain import of a bundle with ref-log records stores none of them: the history lands under `remotes/`.

A delivery replaces a received pointer with no flag when the local branch holds every block the pointer names. `--allow-non-fast-forward` keeps its one meaning: it accepts a delivery that does not extend the pointer it would replace.

An `already-at-tip` delivery whose own publication history reads `older` writes every object it carries, leaves the received pointer unchanged and exits `0`. The text says plainly that the pointer was left as it was. Moving the pointer back would make its own publication history read wrongly later.

#### `bundle import --adopt`

`--adopt` lands a delivered branch as a real local branch, under the same conditions `archive import --adopt` holds. A bundle carries ref-states and no ref-updates unless it was made with `--with-ref-log`. So the receiver signs a ref-update over each delivered ref-state, oldest first (the shape `ref complete` writes), and never trusts the sender's. For a bundle with the sender's records, the records are published instead and no key of the receiver's is read.

Before the first write, `--adopt` checks:

- Every ref-state in the delivered chain (the tip and each predecessor, carried by the bundle or already held) carries a maintainer signature by a key this repository has adopted, through the predicate `verify` uses. The oldest has no predecessor.
- The receiver's own maintainer key, the one `--adopt` signs with, is adopted here too. A bundle made with `--with-ref-log` needs none.
- The ref is absent as a local branch, or is a branch the delivery extends, and no queued work owns the name.
- For a received pointer of the same name, a non-fast-forward delivery needs `--allow-non-fast-forward`.

What it writes: a ref-update for each delivered ref-state, so the local ref log reads as a published branch. The original signers stay on the ref-states, and no maintainer key is trusted by the import. No `remotes/` pointer is written for an adopted branch. When the adopted branch is the current branch it is materialized into the worktree: `materialized into the worktree: files written: N, unchanged: M, deleted: K`. After an adoption, `branch create --from <block id>` and `tag create --target <block id>` work at any block of the adopted history, because a local branch reaches it.

An adoption removes the received pointer `remotes/<ref>` when the adopted chain contains its state, or when the branch holds every block the pointer names. The pointer then says nothing the branch does not. A pointer that names a block the branch lacks stays, and the report names it. An adoption that extends the branch is not judged against a received pointer, so a stale `remotes/<ref>` does not make it need `--allow-non-fast-forward`.

##### A delivery that is not adopted

A delivery that cannot be adopted is not refused for that. It lands under `remotes/<ref>` as without `--adopt`, moves nothing, and the report says why in a sentence you can type: `not adopted: …`.

| the delivery | the report names |
|---|---|
| meets a local branch of the name that it does not extend (both advanced from a shared state, or no state is shared) | `prikk merge --allow-no-audit --into heads/<name> --from remotes/heads/<name>`, or `prikk setup <new-dir>` |
| **leaves out work:** its tip's history lacks the branch's own block, or a block the delivered chain had on the way (checked through every parent, so a merge that got the work back is taken) | `prikk merge --allow-no-audit --into heads/<name> --from remotes/heads/<name>` here; for a block the sender's branch had, that the sender merges it back and sends the branch again |
| is signed by a maintainer key this repository has not adopted, or carries a record signed by one | `prikk trust maintainer add --key-id <id> --public-key <hex>` |
| carries a signature that does not verify | `prikk verify` |
| is a chain the bundle and this repository do not hold in full | the reason and the way out |
| meets unsealed work for the branch, a dirty worktree, or a closed branch, or would close the current branch | the reason and the way out |
| is a tag | that a tag is not adopted; it stays received as `remotes/tags/<name>` |

A file in the way of the delivery's files, on a branch that exists, lands the delivery under `remotes/` the same way. A branch that already holds the bundle's tip, or a state that contains it, has nothing to adopt, and no `remotes/` pointer is written.

Every way out is chosen by whether this repository has a maintainer key that can sign here: one configured, with its seed, and adopted here. `prikk merge`, `ref complete` and `branch reopen` sign. A repository with none is told what the sender does, or plainly that nothing here can. A dirty worktree names *restore those files* only, where this repository cannot sign. `bundle import --adopt` of a tag, with no key of the receiver's, names the import without `--adopt`. It does not name `--with-ref-log`, which `bundle export` refuses for a tag. A delivery that closes the current branch, in a repository with no maintainer key and no other branch, says that making a branch signs a state and whose command that is.

##### A bundle with the sender's records

`--adopt` of a bundle that carries the records advances a branch the receiver already holds. The delivery must extend the local tip: the tip is a state of the delivered chain, every state after it is signed by an adopted maintainer key, so is the record for each of them, and the history replays. The records are published unchanged. No seed of the receiver's is read, except where a delivery's tip block holds the branch's own (below). So a repository with no key of its own, a forge, can follow a branch.

A bundle with no records is published under the receiver's own key, for an existing branch as for an absent one. The two are never mixed in one import. A receiver with no key that can sign is refused before anything is written, with a sentence that names asking the sender for `--with-ref-log` first and `prikk setup` second.

##### A delivery whose tip block holds the branch's own tip block

The delivery does not reach the local tip, but its tip's block holds the local tip's block, through any parent: a merge made on the other machine holds this machine's work. `bundle import --adopt` then moves the branch to it by one state of its own.

- **What it publishes:** one new state after the branch's last, signed with this repository's maintainer key, by the path every publication takes. A bundle that carries records reads no seed otherwise; here the key is opened for this one state.
- **Only when all of this holds:**
  - every new block and every delivered state is judged as an adopting import judges it (one unadopted, unsigned or retired signature anywhere in them, a side parent of a merge included, moves nothing);
  - the advance check of `delivered-history-fails-verify` passes;
  - neither the local branch nor the delivery's tip is closed (a close is never undone);
  - there is no queued work for the branch, and the worktree is clean as for any adoption;
  - this repository has a maintainer key that is adopted here. A repository with no key cannot sign it, and the sentence for a delivery that cannot be adopted stands.
- **What it says:** `heads/main: moved to block B (it holds yours: A), published with your own key as one new state`, and that the sender's chain is not published here and no `remotes/` pointer is written for it. The two chains stay two and the blocks are one, so every later delivery between the two is again this one state, never a refusal.
- **What it leaves alone:** a delivery whose tip block is the branch's own is nothing to adopt and writes nothing, so what this import wrote, sent back, is not a ping-pong. A delivery whose tip is behind the branch, or beside it, moves nothing. `archive import --adopt` does not do this, and a plain `bundle import` never moves a branch.

A delivery that advanced from a shared state and holds neither tip is joined by a merge on one side. A merge adds a state to the chain of the repository it is made in. The other repository, if it has a maintainer key of its own, takes that merge as above. A repository with no key cannot sign it, and the sentence names the order. With a key: merge here, then the other maintainer adopts this repository's `--with-ref-log` bundle in a new repository and works from it. Without one: the other maintainer does that in a new repository, merges there, and sends a `--with-ref-log` bundle, which this repository adopts.

##### A stopped `bundle import --adopt`

The same import again finishes it, files included. Where the branch is the current branch and holds the bundle's tip, or is ahead of it, the import writes the files a stopped run did not write. It says `nothing to adopt`, or `finished the interrupted publication, with the sender's records` where it also finished the publication, and then `materialized into the worktree: …`.

A file the stopped import itself wrote is not a change of yours, whatever the delivery did to it (created, edited or deleted). Only a file that holds something else than the stopped run left is named *modified*. Where you changed one of the files after the stopped run, the import writes none of the files, finishes a publication still to finish, exits `0` and names the way. The way: for each of these files that you changed, keep a copy of your changes elsewhere and put the file back as `heads/main` holds it (`prikk cat --path <path> --ref heads/main --output <path> --force`; a file moved aside reads as missing, and the next run refuses it, unless `heads/main` has no such file), then run `prikk branch switch heads/main`.

#### `bundle preview`

`bundle preview` writes nothing. It reports what `bundle import` of the same delivery would do: the classes, the effects on files, each sealer's outcome and every refusal the import would raise. It takes the import's decision-changing flags: `--adopt`, `--allow-non-fast-forward` and `--max-object-bytes`. `--ref` only chooses which local ref the impact report compares against, and `--format` only the presentation. So it answers for exactly the import that follows with the same arguments.

The import and the preview run one decision. The import takes its locks, runs it, raises the first refusal it lists and applies the rest. The preview runs it with no lock and prints them all (`import_refusals` is `[]` when the import would admit the delivery), so a user who passes `--allow-non-fast-forward` meets the next entry: a class refusal is lifted by the flag and a signature refusal by nothing. They are listed in the order the import meets them:

1. An admission refusal of an object, found in the import's first pass: `forged-publication-signature` (a held block or ref-state re-sent with an extra maintainer signature by an adopted key that does not verify), `admission-refused` (the signature-count bound, an author signature that does not verify) or `store-refused` (the store would not write the object: the same id with a different envelope, an envelope the repository format rejects). The first of these in the bundle's own order.
2. `author-key-conflict`: a key id the bundle carries that conflicts with one this repository has recorded. A failure to read this repository's own author keys is not this: it is listed as `refused`, as is a damaged container at 1.
3. The delivery-class refusal: `rollback`, `diverged` or `does-not-connect`. `object_type` and `object_id` are `null`. `--allow-non-fast-forward` lifts it.
4. `forged-publication-signature` on a new object. It is listed once: not again if the same refusal is already at 1.
5. With `--adopt`: `worktree-files-in-the-way` (a file is in the way of the tip), and `adoption-refused` (the queue owns the branch name, the receiver's maintainer key is not adopted here, and the rest of `bundle import --adopt`'s hard refusals).

With `--adopt` the preview also says where `bundle import --adopt` would land the delivery, and how many states it advances and by what it is published. It does not read your signing seed. It takes the maintainer key id you have configured (the key-id file or `PRIKK_MAINTAINER_KEY_ID`) and judges it against the adopted keys. `bundle import`, which signs, is what proves that key id is the seed's. A seed file that is absent is reported with the import's own sentence.

**The preview exits `0` also where it says *would refuse*:** the exit code says the preview ran, and the lines say what the import would do. Read the lines. It is the look to take before importing a bundle from somebody you do not know, and the only way to check a bundle's signatures before the import: `bundle verify` has no repository to check them against.

What the preview does not do:

- It reports every refusal the first pass of `bundle import` raises, against this repository as it is when the preview runs. It does not run the second pass's per-object checks (a frame that changed after the first pass, an I/O failure while writing). A writer that acts between a preview and the import can change the answer: the import holds its locks and the preview takes none.
- A structurally invalid delivery makes the preview itself fail, with the import's own sentence and a non-zero exit, and not appear as an entry. Examples are a malformed bundle, a missing object, an object over a bound, and a receiver older than the bundle's declared format.
- A delivery is walked by the decision (`bundle import` and `bundle preview`) and by `bundle verify`, which has no repository and nothing to decide.
- The decision's memory is the import's (flat, about 12 MB). The preview's own peak follows the content, because it replays the delivery to report its impact.

`bundle preview --ref remotes/<name>` resolves what was actually received at that name. A `remotes/…` name answers against the received pointer held under that exact name. If none is held there, the command refuses by name, and does not report a misleading *no local history*. A `heads/…` or `tags/…` name is unaffected. The preview always reports the classification `bundle import` of the identical delivery would make, against the received pointer this repository would write to. That is not always the name `--ref` asked to inspect, so it is a second pair of fields beside the `--ref` comparison.

`bundle preview` reports each sealer's own publication-trust outcome. `sound`: the key is adopted and the signature verifies. `unverifiable`: this repository has not adopted the key at all. `invalid`: the key is adopted, but the signature does not verify, which is the condition `bundle import` refuses on. This is reporting only: `bundle import` is the only thing that acts on it. The outcomes are for the signatures on the delivered tip, so a `sound` does not by itself mean the import will admit the delivery. The refusals listed above answer that.

### Options of `bundle`

`bundle export`

| option | meaning | default |
|---|---|---|
| `--ref REF` | the ref to export; a branch or a tag | required |
| `--output <file>` | the file to write | required |
| `--force` | overwrite an existing file | refuses an existing file |
| `--with-ref-log` | carry the sender's signed ref-log records (a branch only); prikk 0.69.0 and older refuse the bundle | no records |

`bundle import`

| option | meaning | default |
|---|---|---|
| `--input <file>` | the bundle to take in | required |
| `--adopt` | land a delivered branch as a local branch, if it can be | store it as `remotes/<ref>` |
| `--max-object-bytes N` | the bound for one object's encoded size, its content plus a 69-byte header: a file of N bytes needs a bound of at least N + 69 | the repository's `incoming.max-object-bytes`, else 256 MiB; see [Size bounds on incoming artifacts](#size-bounds-on-incoming-artifacts) |
| `--allow-non-fast-forward` | accept a `rollback`, a `diverged` delivery or one that `does-not-connect` over an existing received pointer | refuses them |
| `--format json` | print `bundle-import-report-v1`, or a `refusal-v1` document | text |

`bundle preview`

| option | meaning | default |
|---|---|---|
| `--input <file>` | the bundle to look at | required |
| `--ref REF` | the local ref the impact report compares against | the current branch |
| `--adopt`, `--max-object-bytes N`, `--allow-non-fast-forward` | as for `bundle import`; they change what the preview answers | as for `bundle import` |
| `--format json` | print `bundle-preview-v1`, or a `refusal-v1` document | text |

`bundle verify`

`bundle verify` checks the structure of the file, that every reference inside it resolves, and that every object's content has the id it is named by. **It checks no signature**, and a signature is covered by no object id, so a bundle in which a signature was changed passes it. `bundle preview` checks them.

| option | meaning | default |
|---|---|---|
| `--input <file>` | the bundle to check; no repository is needed | required |
| `--max-object-bytes N` | as for `bundle import` | 256 MiB (there is no repository to hold a setting) |
| `--format json` | print `bundle-verify-v1`, or a `refusal-v1` document | text |

### What `bundle` refuses

Every refusal exits `1` and writes nothing, unless a row says otherwise. A missing required option, or an option the command does not have, is a usage error: exit `2`, as `error: bundle export requires --output`. The [plain error classes](../commands.md#error-classes) cover the rest.

| the command refuses | the program prints | way out |
|---|---|---|
| a bundle file that is not there | `failed to open bundle at <path>: No such file or directory (os error 2)` (JSON: `input-not-found`) | name the file |
| a bundle that is cut short, changed or not a bundle | `malformed persisted data: unexpected end of bundle: …` (JSON: `input-undecodable`) | get a fresh copy, and check it with `bundle verify` |
| an object over `--max-object-bytes` | `an object in this input declares <n> bytes, over the limit of <m> bytes (…), set by --max-object-bytes` | raise the bound only if you trust the source |
| `export` over an existing file | `refusing to overwrite existing file at <file> (pass --force to overwrite it intentionally)` | `--force`, or another path |
| `export` of a ref that does not exist | `precondition not met: ref <name> does not exist in this repository` | name a ref that exists |
| `export` of a ref that reaches an object over 256 MiB | `an object declares <n> bytes, over the per-object bound of 268435456 bytes`; nothing is written | a branch that does not reach it exports. The way to a store without such an object is in [Backup and Restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit) |
| `export` of a ref whose pointer is an earlier record of its own ref log | `precondition not met: bundle export refuses <ref>: the ref log is ahead of the pointer index for <ref>, …` | `prikk doctor --rebuild-pointer-index --plan-only`, then without `--plan-only` |
| `export --with-ref-log` of a tag | `precondition not met: --with-ref-log is for a branch (heads/...): bundle import --adopt adopts branches only, and <ref> is not one` | export the tag without the flag |
| `export --with-ref-log` of a branch with a state that has no record here | `<ref>'s ref log holds no record for RefState <id>, so a bundle with its records cannot be made: the interrupted publication is finished this way: …; then export again` | the sender runs `prikk ref complete <ref>` and exports again |
| a bundle from a repository of format 8 or later, or with a non-ASCII path whatever it declares, into a repository of format 6 or 7 (`bundle import`, `bundle preview`, `archive import`; `repository-format-too-old`) | ``this bundle declares repository format <n>, and this repository is format <m>; … Run `prikk format upgrade` to move this repository to format 10 (a prikk older than this one cannot open a format-10 repository), then import again; nothing was written`` (a plain upgrade moves a repository to the default format, 10) | `prikk format upgrade`, then the same import. This is a precondition, not damage |
| a declared format this build does not know (`bundle verify`, `bundle preview`, `bundle import`; `outside-version-rule`) | `bundle declares repository format <n>, which this build does not know how to read; that is outside what this version … so this is not damage -- refusing the whole bundle` | the file's checksum was sound: use a prikk that reads that format, or ask the sender for a file made in a format you have |
| `import` of a `rollback`, a `diverged` delivery or one that `does-not-connect`, when a received pointer already exists for that name | ``precondition not met: bundle import: this delivery classifies as `rollback` against remotes/heads/main's current pointer -- refusing rather than silently rewriting received history; pass --allow-non-fast-forward …`` (the class and the pointer are named) | `--allow-non-fast-forward`. Where the pointer holds work the local branch does not, merge it first. A delivery with no pointer to replace, or `already-at-tip` or a genuine `fast-forward`, is never refused on this ground |
| an object its own ref does not reach, or a block or ref-state with no maintainer signature (`verify`, `preview`, `import`, with or without `--adopt`) | ``bundle carries <type> <id>, which nothing in the bundle names: the file is damaged, or it was not made by `prikk bundle export`; ask the sender for it again -- refusing the whole bundle, no partial write``; or `bundle carries <type> <id> with no maintainer signature: no key could ever vouch for it here; …` | ask the sender for the file again |
| a new patch whose author signature does not verify against the keys this repository holds and the keys the bundle carries (`preview`, `import`, with or without `--adopt`, whether or not anything advances; `admission-refused`) | ``bundle carries patch <id> whose author signature does not verify: … -- the file is damaged, or it was not made by `prikk bundle export`; ask the sender for it again`` | ask the sender again. A damaged carried key reads the same way. A signature with no key anywhere to check it against is not a failure |
| a key id the bundle binds to a second key (`preview`, `import`; `author-key-conflict`) | `author key_id <id> already has a different recorded public key (<hex>); one key_id binds to one public key …` | none for that history: one key id binds to one key. For the legacy default id `author` the sentence says to sign under a distinct one |
| a block or ref-state with a maintainer signature that names an adopted key and does not verify against it, on any block or ref-state the delivery carries and not only its tip (`bundle import`, `archive import`; `forged-publication-signature`) | the check `verify` and `seal` apply to publication objects (`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`), then `a forgery, or another maintainer using the same key id; …` and the way below | see below the table |
| records that contradict their own ref-states, or records under a scope that does not declare them: a record for another ref, for a state the bundle does not carry, two for one state, an unsigned record, a field that disagrees (`verify`, `preview`, `import`) | the bundle is refused whole | ask the sender for it again |
| a patch with a path this version's path rule refuses (`bundle verify`, `preview`, `import`, `archive import`; `outside-version-rule`) | the message names the path and says it is outside what this version of `prikk` accepts, and that a newer version may have written it | this is not damage: read it with a newer prikk ([Refusals and JSON](../commands.md#refusals-and-json)) |
| `import --adopt` of a bundle without records, with no receiver key that can sign | a sentence that names asking the sender for `--with-ref-log` first and `prikk setup` second | as it says |
| `import --adopt`, `preview --adopt`: a hard adoption refusal that has no id of its own (a queue that owns the branch name, a receiver whose maintainer key is not adopted; `adoption-refused`) | the sentence names the cause | the sentence names the way |
| `import --adopt`, `preview --adopt`, for a branch new here: files the current branch does not track are where the write would put its files, or a file or a link is where the delivery needs a directory (`worktree-files-in-the-way`) | `<n> file(s) are in the way of heads/main's files: d/x.txt (it needs d to be a directory, and that is a file here); move them aside before adopting heads/main (nothing was written)` | move them aside, then import again. On a branch that exists the delivery lands under `remotes/` instead |
| `import --adopt`, `preview --adopt`: an advance, or a first adoption, where an object the adoption brings would fail `prikk verify` (`delivered-history-fails-verify`) | the message names the object and `verify`'s reason | the same import without `--adopt`, then `prikk extract --ref remotes/<ref> <dir>` or `prikk cat --ref remotes/<ref> --path <file>` read the files |
| `preview --ref remotes/<name>` where no pointer is held under that exact name | `precondition not met: bundle preview: no received pointer is held at remotes/<name> -- refusing rather than reporting a misleading no-local-history answer for a name that does not resolve` | name a received pointer that exists (`prikk branch list` shows them) |

**A forged maintainer signature.** A signature that names a key id this repository has adopted but does not verify against that key is a forgery, or another maintainer who happens to use the same key id. The message names both causes and a route for the honest one. The sending maintainer signs under a distinct key id: `prikk key generate --out <path>` makes one, pointed at by `PRIKK_MAINTAINER_SEED_FILE`; on Windows, `prikk key generate`, saved as it prints. The receiving repository adopts that id with `prikk trust maintainer add --key-id <that id> --public-key <its public key>`.

Two installations that share the legacy default id `maintainer` ([a seed with no key-id file](../release-compatibility.md#what-older-releases-left)) refuse a delivery between them here, instead of importing and failing a later `verify`. A signature by a key this repository has never adopted is a different condition (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`). It is not refused: that history still imports, untrusted, and the way to gain trust in it is `trust maintainer add` followed by an ordinary `verify`.

### Output of `bundle`

`bundle import` prints the received or adopted ref, the class and `ref state chain`, and the counts of objects. For an adoption it also prints what was adopted and what was removed or written to the worktree. For example, a plain import, with the key not adopted:

```text
received remotes/heads/main
RefState: 1fabb89cf44212875bdfeac668e3b4984f4e67b99139754cbbd731db9e44fbf6
objects: 5
new objects: 5
author key material: 1 recorded (continuity only, not a trust decision)
class: no-local-history
note: no local ref was created or advanced, and no MAINTAINER key was trusted; …
```

`bundle export`, `bundle verify` and `bundle preview` print `ref-log records:`: `none carried`, `K carried, one per state`, or `K carried, for K of N states (bundle import --adopt needs one per state)` when a bundle has records for some states only. A plain import prints `ref-log records: K carried, none stored`.

`bundle preview` prints one `bundle import of this delivery would refuse: <id>` line for each entry of `import_refusals`, with the sentence indented under it, and nothing when the list is empty. With `--adopt` it prints `bundle import --adopt of this delivery would land: <ref> (<how>)`, where *how* says what the landing is (a local branch that is advanced, moved to a block, or already holds it) or `not adopted`. Where there is nothing to adopt it prints `bundle import --adopt of this delivery: <ref>: nothing to adopt`, with the reason under it, and no class line. It prints the received-pointer class line only when the delivery lands as received.

When the branch would move to a block that holds its own, the preview says `would land: heads/main (a local branch, moved to block B (it holds yours: A), published with your own key as one new state)`.

The JSON of `bundle import` is `bundle-import-report-v1`, of `bundle preview` `bundle-preview-v1` and of `bundle verify` `bundle-verify-v1`; every field is in [JSON](../json.md#bundle-import-report-v1). These matters are about the command and not a field's meaning:

- `bundle import` reports the class against the received pointer. `bundle preview` reports `class` against the local branch (`local_ref`), beside `connectivity`, which says it in fewer words (`already-at-tip` and `rollback` both read `already-included` there), and reports the class against the received pointer as `import_class` and `import_ref_state_chain`. These are distinct from `class` and `ref_state_chain`, which answer only the `--ref` comparison.
- `ref_log_record_count` and `manifest.scope` say what a bundle carries. `object_count` counts objects and not the records. `ref_state_count` says how many states the bundle carries.
- `pointer_updated` is `false` only for an `already-at-tip` delivery whose own publication history reads `older`: it writes every object and leaves the pointer.

A refusal under `--format json` is a `refusal-v1` document ([the document](../json.md#refusal-v1)) with `"command": "bundle-import"` or `"bundle-preview"`. A damaged or cut bundle is `input-undecodable`, and the other ids are those every command shares (`input-not-found`, `lock-conflict`, or the fallback `refused`: [Refusals and JSON](../commands.md#refusals-and-json)). The ids of the exchange commands:

| `refusal` | `bundle import` | `bundle preview` | `archive import` |
|---|---|---|---|
| `rollback`, `diverged`, `does-not-connect`, `forged-publication-signature`, `author-key-conflict`, `admission-refused` | yes | listed | yes |
| `worktree-files-in-the-way` | yes (`--adopt`) | listed (`--adopt`) | yes (`--adopt`) |
| `delivered-history-fails-verify` | yes (`--adopt`) | listed, with no *applies cleanly* beside it | yes (`--adopt` of a ref new here) |
| `outside-version-rule`, `repository-format-too-old` | yes | yes | yes |

*listed*: in `import_refusals[].id`, with `bundle preview` printing no refusal itself. *yes*: a `refusal-v1` document. `bundle import` also prints `store-refused` and `adoption-refused`, which the preview lists. `bundle import` prints every id the preview lists, so the id of a refusal in the preview is the id it has in the import.

## `archive`

```sh
prikk archive export <file> [--format json]
prikk archive verify <file> [--format json]
prikk archive import <file> [--adopt] [--allow-non-fast-forward] [--format json]
```

An archive is the whole repository in one file. `export` writes it, `verify` checks it and `import` takes it in, as received history or, with `--adopt`, as local branches and tags.

### What `archive` does

#### `archive export`

`archive export` leaves out what nothing reaches. *Reached* is `verify`'s own walk: every local ref's state, every received ref's, accepted work not yet sealed, and what the trust chain names (a retirement's point). A tag is reached when a reached ref-state names it. Claims and attestations travel.

Left out is what `verify` lists as `unreached_objects`, and the earlier of two records of one block or ref-state (`verify` judges the later). The export prints the counts of what it left out and the accepted, unsealed patches it carried: see *Output of `archive`*.

**The filter applies only when the walk finished and nothing it relies on is damaged.** A leftover of a stopped write, which `verify` does not call damage, does not stop the filter and is not carried. It is half a record at the end of a container, or bytes between records that a later write overran.

What `verify` calls failed leaves nothing out. That is a record that does not parse and that the object index names, an index entry whose record is not there, an object that cannot be read or is named and not held, a pointer or index file that cannot be read or disagrees with the ref log, or a received index whose file is gone while a ref-state nothing reaches is held. The export then prints ``not filtered: <why>. This archive carries everything the repository holds, so content that was taken back (…) may be in it``.

What only the trust chain names, and this repository was never given (a retirement's point on a branch that is not sent to you), is not a hole. It is one only if a container holds a record of it that the object index lost.

When it filters, the export says in a `note:` line (JSON: `left_out.cautions`) what an append-only file cannot say. The received index ends in a partial record. Or it holds no ref, and no `received remove` emptied it, or a `received remove` ran and its recovery-log entry does not name some ref-state that was left out. A stopped import leaves the same bytes, and so does a received index that lost its records. So a received branch missing from the archive may have been named there.

Work taken back with `sync unaccept` is not carried, and pending work under a retired author key travels: see [Work taken back, and a retired key](../../guide/backup-restore.md#work-taken-back-and-a-retired-key).

#### `archive verify`

`archive verify` checks the archive's own internal consistency, and does not trust it. It reports each carried maintainer key's status in the receiving repository, in the text and in JSON's `"status"`. The status is one of these fixed strings, computed against the repository `archive verify` runs from and never against the archive's own carried trust policy:

| status | meaning |
|---|---|
| `adopted` | the same key id and the same public key are already adopted here |
| `carried, not adopted` | this key id is not adopted here at all |
| `carried, conflicts with an adopted key` | this key id is adopted here, under a different public key |
| `carried, not checked against a repository` | `archive verify` runs outside any repository (it prints nothing about it), or a `.prikk` is present and could not be read (a corrupted `FORMAT` marker or trust-policy container), which prints exactly one line to stderr naming that a repository is here but unreadable |

This is reporting only. The consistency check and its exit code are unaffected, and trust remains the receiver's own adopted set, never the archive's.

A signature by a key the archive does not carry (a received branch the source never trusted, say) is named, one line each, as `not checked: MAINTAINER key <id> is not carried by this archive`. It is not refused, and the exit code stays `0`: trust is the receiving repository's decision.

An archive of a repository that lost content its history needs (a blob container cut short, say) is still an archive, and may be the only backup. `archive verify` names each blob that is missing and the patch that needs it:

```text
missing content: blob <id> is needed by patch <id>, and is not in this archive
```

It prints at most ten such lines, then `missing content: and <n> more blob(s) the history needs`. It exits `1`, and in JSON `"ok"` is `false` and `missing_content[]` lists them. Its last line says to keep any older backup, so that a script that keeps the newest archive that verifies does not delete the last sound one. Content that a deleted file held is not missing and is not listed.

`archive import` of it succeeds, exits `0` and says the same on stderr. `prikk verify` in the receiving repository then fails until a sound copy of the history is imported over it (`prikk archive import <a sound archive>`). `archive import --adopt` refuses it before the first write (`delivered-history-fails-verify`).

A carried patch outside this version's path rule that no ref the archive carries reaches is held, not refused. An archive made by an older prikk carries every stored object, so it can carry such a patch (after `received remove`, say). `archive verify` and `archive import` judge it as `verify` does. Reached by a carried ref, it refuses the archive (see *What `archive` refuses*). Reached by nothing, it is admitted and held as an unreached object, with `warning: patch <id>: a path in it is outside what this version … nothing this archive carries reaches it, so it is held as an unreached object and this is not a failure` (JSON: `unreached_outside_version_rule`). The receiving repository's `verify` then passes with the warning for the block, as the source's did. Damage (an empty path, say) is never held.

#### `archive import`

`archive import` classifies each landing as `bundle import` does and refuses the same classes under the same flag, `--allow-non-fast-forward`.

- **A received landing** (the default, and `--adopt`'s own fallback for a ref it did not adopt) is classified against the received pointer of the same name. A landing with no pointer to replace, or one that is `already-at-tip` or a genuine `fast-forward`, is never refused on this ground. An `already-at-tip` landing whose own publication history reads `older` leaves the received pointer unchanged, as `bundle import` does.
- **Every landing is classified against the local repository before anything is written.** A refusal leaves the repository as it was found: no object written, no unfinished import record behind. A refusal raised later, once the import has written its first object (a file that changed after the check: *the archive changed while it was being imported*), cuts the import back itself before it exits and leaves the repository as it was found. A kill during that cut leaves the unfinished import record. Resuming an interrupted import (after a real crash, say) works the same way, and still catches the pointer moving again in the gap before the resume.
- **`--adopt` also checks the received pointer already held at the name a ref would otherwise land under** (`remotes/<ref>`), before it adopts a real local branch. The same classes refuse the same way, under the same flag. When the flag lets the adoption through, the landing's `"remote_reason"` names the class, even though the adoption succeeded.
- **A local branch of that name already exists:** `--adopt` lands the delivery as `remotes/<name>`, classified against the received pointer only (often `no-local-history`). The report says that a local branch of the name exists, that adopting onto it is not done, and where the history is kept. The local branch is neither compared nor moved.

What `--adopt` does with a tag, with what is already here, and after it publishes:

- **A tag is adopted** when its `RefState` and its tag object are signed by an adopted key and the history of its block passes the judgement a branch's does. A tag that does not pass lands under `remotes/tags/<name>` with the reason (for a key this repository has not adopted: `not adopted -- ref-update <id> has no trusted MAINTAINER signature`). A tag never makes the import refuse.
- **Already here:** a tag at the same block, and a branch at the archive's tip or ahead of it, are reported as `already here (… nothing was written for it)`. A branch that is behind or has diverged lands under `remotes/<ref>`. A local tag at another block is not moved: the archive's tag lands under `remotes/tags/<name>` and the report names both blocks.
- **A name collision** is possible without `--adopt`: the exporter's own ref and one of its carried received pointers would land at the same `remotes/<ref>`. The exporter's own ref wins, and the report says `remotes/<ref>: not landed -- collides with the exporter's own ref at this name; the exporter's ref wins (would have landed RefState <id>)`. The objects of both are imported. Where `--adopt` adopts the exporter's ref as a local branch, the pointer lands at `remotes/<ref>` and nothing collides.
- **After it publishes,** an adopting import replays each adopted branch once and records the blocks that replay confirmed where `prikk verify` records them. The next `commit` or `extract` then does not replay the whole history; the import reads the content once more. A block that does not replay does not fail the import: stderr says ``the imported history did not replay cleanly at block <id>; run `prikk verify` ``. A history that lands under `remotes/` is not replayed.

A resumed `--adopt` import and the cut of a refused one are described at [`archive import --adopt`](record.md#archive-import---adopt). A resume and `doctor --cancel-import` both remove the stale temporary files in `.prikk` that a killed cache write left, where their writer is judged gone; one whose writer is running or cannot be judged is kept. The resume says `removed <n> stale temporary file(s) the interrupted run left in .prikk (…)` on stderr.

A run that starts while a `doctor --cancel-import` of the same journal runs writes nothing and exits `1`: `lock conflict: the import journal changed while this import was starting …`. Run the same import again.

### Options of `archive`

`archive export`

| option | meaning | default |
|---|---|---|
| `<file>` | the file to write | required; an existing file is refused |
| `--format json` | print `prepo-export-report-v1` | text |

`archive verify`

| option | meaning | default |
|---|---|---|
| `<file>` | the archive to check; no repository is needed | required |
| `--format json` | print `prepo-verify-report-v1` | text |

`archive import`

| option | meaning | default |
|---|---|---|
| `<file>` | the archive to take in | required |
| `--adopt` | land each ref as a local branch or tag, if it can be | store each as `remotes/<ref>` |
| `--allow-non-fast-forward` | accept a `rollback`, a `diverged` landing or one that `does-not-connect` over an existing received pointer | refuses them |
| `--format json` | print `prepo-import-report-v1`, or a `refusal-v1` document | text |

### What `archive` refuses

Every refusal exits `1`. `archive import` and `archive verify` refuse a format of an artifact the same way `bundle import` does; see *What `bundle` refuses*.

| the command refuses | the program prints | way out |
|---|---|---|
| `export` over an existing file (`destination-exists`) | `refusing to overwrite existing file at <file> (remove it first, or choose a new path)` | remove it, or choose a new path |
| `export` while a session holds queued, unsealed commits (JSON: `refused`) | ``precondition not met: export refuses: at least one active session holds queued, unsealed commits, which live only in that session's own WAL and would be silently lost from the archive -- run `prikk seal` for each named session first, then export again:`` and a line for each session | `prikk seal`, then export again |
| `export` when a ref has a publication state that `verify` already blocks on | ``precondition not met: export refuses: at least one ref has a publication state this repository's own `verify` already blocks on, …`` and a line for each ref, with the remedy | the remedy named for each ref, then export again |
| `export` when the ref log has a damaged record inside it | ``integrity error: archive export refuses: the ref log has a damaged record inside it, and no import takes an archive of it; make a bundle of each branch (`prikk bundle export --ref <branch> --output <file>`) and adopt each in a new repository with `prikk bundle import --input <file> --adopt` `` | a bundle of each branch, adopted in a new repository ([Troubleshooting](../../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped)); an incomplete end alone is not damage inside, and the export goes on |
| `export` when an object the archive would carry is over 256 MiB (a branch reaches it; or the walk could not be finished, so everything is carried) | ``export refuses: the object <id> (in the blob container) is <n> bytes, over the per-object bound of 268435456 bytes, and the archive would carry it; … Nothing was written. This repository cannot be archived as it is: a copy of `.prikk/` is its backup`` (where the walk could not be finished it adds *Nothing could be left out of this archive, so every object here is judged, also one that nothing reaches: \<why\>*) | a copy of `.prikk/`; a bundle of each branch that does not reach the object, adopted in a new repository: see [backup and restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit). An object over the bound that nothing reaches (after `uncommit`, say) is left out and does not refuse |
| `import`, `verify` of a patch whose own operations do not decode | the same check `bundle import`'s admission runs, before anything is written | ask the sender for the archive again; a change `bundle import` would refuse is refused here, never landed or reported as internally consistent |
| `import` of a `rollback`, a `diverged` landing or one that `does-not-connect`, over a received pointer | the class is named | `--allow-non-fast-forward` |
| `import` of a block or ref-state with a forged maintainer signature, on any one the delivery carries | as `bundle import`: see *A forged maintainer signature* above | as there |
| `import --adopt` of a ref new here, with an object that would fail `prikk verify` (`delivered-history-fails-verify`) | as `bundle import` | the same import without `--adopt`, then `prikk extract --ref remotes/<ref> <dir>` or `prikk cat --ref remotes/<ref> --path <file>` |
| `import --adopt` where files the current branch does not track are where the write would put its files (`worktree-files-in-the-way`) | the message names them; nothing was written | move them aside |
| `import` of an archive that is not what `prikk archive verify` accepts (a signature that does not resolve, a damaged record; `archive-not-consistent`) | the sentence names it, before any object is written | ask the sender for the archive again |
| `import`, `verify` of a patch outside this version's path rule that a carried ref reaches (`outside-version-rule`) | as for `bundle`: the message names the path and says it is outside what this version accepts | not damage: see *What `bundle` refuses*. A patch no carried ref reaches is held, not refused |

### Output of `archive`

`archive export` prints the counts of what it wrote, then what it left out, when something was:

```text
exported ../a2.archive
repository format: 8
tool version: 0.72.0
  patch: 3
  …
local branches: 1
tags: 1
received refs: 0
archive bytes: 8047
left out: 1 object(s) that nothing reaches (blob 1); `prikk verify` lists them; a copy of .prikk/ keeps them
```

It adds the lines about what it left out, each only when its count is not `0`: ``left out: N object(s) that nothing reaches (kinds); `prikk verify` lists them; a copy of .prikk/ keeps them``, and ``accepted, not sealed: N patch(es) are carried; `prikk sync pending` lists them``. In `--format json` the `left_out` object holds the same counts. With `not filtered`, nothing was left out and JSON's `left_out.filtered` is `false`.

`archive import` prints, for each landing, where it landed, its `class` and, where a pointer was compared, `ref state chain`:

```text
heads/main: landed as remotes/heads/main
  class: no-local-history
```

With `--adopt`, an adopted landing reads `heads/main: adopted as a local branch`, and a landing that was not adopted reads `landed as remotes/heads/main (not adopted -- …)`. A current branch is then materialized into the worktree: `materialized into the worktree: files written: N, unchanged: M, deleted: K`.

`archive verify` prints `structurally sound`, `reference closure sound`, the signatures checked and each carried maintainer key with its status, and ends with `note: internally consistent -- not trusted; …`. It exits `1` where the archive is not consistent.

The JSON of the three is `prepo-export-report-v1`, `prepo-verify-report-v1` and `prepo-import-report-v1`; every field is in [JSON](../json.md#prepo-import-report-v1). Each entry of `landings` in the import report carries `"class"` and `"ref_state_chain"`, with the names and values of `bundle import --format json`. A refusal prints the same `refusal-v1` document as `bundle import`, with `"command": "archive-import"` (and `archive-export`, `archive-verify` for the others). `archive import` prints the same ids for the same refusals as the table under *Output of `bundle`*, and `archive-not-consistent` for an archive that is not what `archive verify` accepts.

## `sync`

```sh
prikk sync summary --output <file>
prikk sync compare --summary <file>
prikk sync have <ref> --output <file>
prikk sync build <ref> --have <file> --output <file> [--force]
prikk sync accept <file> [--max-object-bytes N] [--claims-out <file>] [--force] [--format json]
prikk sync pending [--format json]
prikk sync unaccept <patch-id>... [--format json]
prikk sync seal <ref> --claim <id>
prikk sync seal <ref> --claims <file>
prikk sync tags
prikk sync adopt-tag tags/<name>
```

Two repositories exchange work through files: one builds an artifact, the other accepts it and seals it under its own key (prikk has no network code). [Sync](../../guide/sync.md) walks the loop step by step.

### What `sync` does

| command | what it does |
|---|---|
| `sync summary` | writes a summary of this repository's `heads/*` refs |
| `sync compare` | compares this repository's refs with a summary from another repository, and prints each ref as `in-sync`, `differs`, `remote-only` or `local-only` |
| `sync have <ref>` | writes the list of patches this repository holds for `<ref>`, which the sender needs to build an artifact |
| `sync build <ref>` | builds an artifact with what the have-list lacks (patches, blobs, claims, tags); when nothing is lacking it prints `<ref> is already in sync -- no artifact written` and writes nothing |
| `sync accept` | verifies and stores what an artifact carries, and reports it |
| `sync pending` | lists the patches that are accepted and not yet sealed |
| `sync unaccept` | takes accepted work that is not sealed back |
| `sync seal` | seals the patches of accepted claims into blocks on `<ref>`, under this repository's maintainer key |
| `sync tags` | lists received tags and how each one resolves |
| `sync adopt-tag tags/<name>` | makes a local tag, signed by this repository, from a received tag |

An artifact that `sync build` writes holds repository content in the clear. prikk does not encrypt it: move it only over a channel you trust.

#### `sync accept`

`sync accept` stores what the artifact carries and seals nothing. It never adopts a key, a transition or a retirement from an artifact.

In a repository of format 12, an artifact that holds a claim `sync unaccept` took back brings the claim back. `accept` then writes the *accepted* record after the objects, also when no object is new, and says `accepted again: N claim(s) … are pending again (nothing in this artifact was new: …)`. `--format json` lists them as `accepted_again_claims`.

Before its first write, `accept` reads the log of work taken back (`.prikk/unaccepted.container`). Under *What `sync` refuses* are the two states of that log it refuses to go on from.

#### `sync pending`

`sync pending` lists the patches this repository holds that a held claim names and no held block names. A block counts whether or not a ref reaches it: a block that was rolled back, or that `received remove` left unreached, still excludes its own patches. Work that `sync unaccept` took back is not listed. Where the log of work taken back ends in an incomplete record (a stopped `sync unaccept` or `sync accept`), the output ends with one `note:` line saying that the last of those commands may not have been done (JSON: `unaccepted_log_incomplete_end_bytes`, the bytes of that end, `0` otherwise); `sync pending` itself goes on.

The listing is read only. `sync seal` judges a claim against the target ref's history, not against this listing.

#### `sync seal`

`sync seal` judges a claim against the history of the ref it seals onto. A claim's patches count as already sealed (`claim <id>: <ref> was already fully sealed -- no-op`) only when a block reachable from the ref's tip carries them. A block that some other ref sealed does not count, so the line is never printed for a ref that does not hold the patches.

A claim whose `parent_block_ids` name a block the tip does not reach is refused before anything is written, the whole batch included. Sealing it would put the patch on whatever the tip is and drop the history the claim was made on.

Block ids can differ between repositories, so *reaches* is judged by patch. A parent is reached when its id is in the tip's history, or when every patch of its own ancestry that this repository can name is in the tip's history. This repository names them from the block when it holds it, else from the claims it holds for it. A parent that is neither a held block nor the subject of a held claim cannot be judged, and is not reached.

`--claims <file>` seals the claims in the file parents first, whatever their order in the file. A file that carries a branch's whole chain onto an unborn `<ref>` passes, as each claim's parent is the one before it.

#### `sync unaccept`

`sync unaccept` takes accepted work that is not sealed back (format 12): exactly the patches named, or nothing. The ids must be all the patches of every claim that holds any of them, and of every pending claim that builds on those. Otherwise it refuses and prints the command that works.

An id that was taken back before counts as named and changes nothing. When every id is of that kind it prints `taken back: 0 patch(es) in 0 claim(s)` and exits `0`.

The work is recorded in one log, `.prikk/unaccepted.container`, as one record for the whole command. A command that would take back more than 65,536 claims refuses before it writes. A stop therefore leaves all of the work taken back, or none of it.

The patches, blobs and claims stay on this disk: `verify` calls them unreached, as after `uncommit`, and an archive made before still holds them. [Backup and Restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit) says how to get a store without them.

The same work comes back when you accept an artifact that carries it: the same one, or a later one from the same branch, which carries the earlier work it builds on. Keep the artifact if you may want the work. To keep it away, do not accept from that branch, and look at `sync pending` before you seal.

Who learns of the work taken back:

| command | what it shows |
|---|---|
| `sync pending` | stops listing the patches, and ends with a `taken back here: N patch(es) …` line (`taken_back_patches` in JSON) |
| `sync seal --claim` | refuses a claim taken back, and names accepting again |
| `verify` | calls the patches unreached |
| `archive export` | leaves out the patches, the blobs and the claims, and counts the claims: `left out: N claim(s) of work taken back` |
| `show` | says `no longer accepted here` |

`archive import` never brings a claim back: a claim the log does not know is pending, and a claim taken back stays so.

`sync have`, `bundle export` and `bundle import` do not read the log of work taken back: a damaged log changes none of them.

#### `sync adopt-tag`

`sync adopt-tag tags/<name>` takes the received tag's full name, with `tags/`. It finds the block of this repository that holds the tag's patch set, and makes a local tag there, signed by this repository's maintainer key. `sync accept` alone does not make it: the patch set must be held by a block of a local branch or tag, which `sync seal` makes. Until then `sync tags` says `resolution: NotHeld (no branch here holds the history the tag names; …)`, and after it `resolution: Resolved <block>`. The refusal says the same and what helps: the branch that holds the tag's history must be here first, as a local branch.

An adopted tag stays listed by `sync tags`, with its received signature outcome. The refusals are in *What `sync` refuses*.

### Options of `sync`

| option | meaning | default |
|---|---|---|
| `--output <file>` | `summary`, `have`, `build`: the file to write. `summary` and `have` replace a file that exists; `build` refuses to unless `--force` is given | required |
| `--summary <file>` | `compare`: a summary that `sync summary` wrote in another repository | required |
| `--have <file>` | `build`: the have-list that `sync have` wrote in the repository that will accept the artifact | required |
| `--force` | `build`: replace `--output` when it exists. `accept`: replace `--claims-out` when it exists | off |
| `--max-object-bytes N` | `accept`: the bound on one object's encoded size; see [Size bounds on incoming artifacts](#size-bounds-on-incoming-artifacts) | `incoming.max-object-bytes` in `prikk config`, else 256 MiB |
| `--claims-out <file>` | `accept`: writes the ids of the claims the artifact carries, one per line; `sync seal --claims` reads such a file | none |
| `--claim <id>` | `seal`: seals one accepted claim | required, or `--claims` |
| `--claims <file>` | `seal`: seals the claims named in the file, one id per line | required, or `--claim` |
| `--format json` | `accept`, `pending`, `unaccept`: one JSON document in place of the text; `seal` and the other subcommands have none | text |

### What `sync` refuses

Every refusal prints `error: …`. Exit codes are in [Exit codes](../commands.md#exit-codes), and `refusal-v1` is in [Refusals and JSON](../commands.md#refusals-and-json). A file over a size bound is refused before it is read: see [Size bounds on incoming artifacts](#size-bounds-on-incoming-artifacts).

| refusal | exit | way out |
|---|---|---|
| `error: precondition not met: sync seal <ref>: claim <id> builds on block <id>, which <ref> does not reach (…) …` (nothing is written; the parenthesis says `<ref> has no history yet` or `<ref> is at block <id>`) | `1` | the message names one of the ways below |
| `error: precondition not met: claim <id> was taken back in this repository …` (`sync seal --claim`) | `1` | accept an artifact that carries the claim: `prikk sync accept <artifact>` |
| ``error: integrity error: the log of work taken back (`.prikk/unaccepted.container`) ends in an incomplete record …`` (`sync accept`, `sync unaccept`, and since 0.73.0 `sync seal` and `archive export`) | `1` | `prikk doctor --repair-tails`, which says that the last `sync unaccept` or `sync accept` may not have been done (`prikk sync pending` shows what is pending), then run the command again |
| `error: integrity error: the log of work taken back (…) is missing` or `… has a record at byte offset <n> that does not read …` (`sync accept`) | `1` | `prikk doctor --unaccept-all --plan-only` shows what `prikk doctor --unaccept-all` would do; or restore the whole `.prikk/` from a copy made before the damage |
| `error: refusing to take back only some of this work …` (`unaccept-incomplete`) | `1` | it names each patch that is missing and why, and prints the whole command that works; run that |
| `error: refusing to take back sealed work …` (`unaccept-sealed`) | `1` | it names the branches that reach the patch; `prikk rollback-draft` undoes sealed work |
| `error: refusing: no accepted, unsealed patch here has these ids …` (`unaccept-not-accepted`) | `1` | `prikk sync pending` lists the patches that can be taken back |
| `error: precondition not met: taking accepted work back needs repository format 12 …` | `1` | `prikk format upgrade --to 12`; there is no way back from format 12 |
| `error: sync unaccept requires one or more patch ids …` | `2` | name the patches |
| ``error: integrity error: have-list names ref <a>, but <b> was requested`` (`sync build`) | `1` | the have-list was made for another ref: `prikk sync have <b> --output <file>` in the receiving repository, then build again |
| `error: invalid name: ref <name> is not a local tag ref; expected tags/<name>` (`sync adopt-tag v1`) | `1` | name the tag `tags/<name>` |
| `error: integrity error: no received tag named tags/<name> -- nothing to adopt` | `1` | `prikk sync tags` lists the received tags |
| `error: precondition not met: received tag tags/<name> (<id>)'s patch set is not held locally yet -- no branch here holds the history the tag names. Nothing is damaged: bring the branch that holds that history here first (…), then adopt the tag` | `1` | bring the branch that holds the tag's history here first: `prikk bundle import --input <file> --adopt` of a bundle of it, or `prikk sync seal` for work taken in with `prikk sync accept`; then `prikk sync adopt-tag` again. Nothing is damaged, and `doctor --repair-index` finds nothing here. A branch that is only *received* (`remotes/heads/<name>`) does not count |
| `error: integrity error: patch-set digest resolves to <n> distinct local blocks, refusing to pick: <ids>` (`sync adopt-tag`) | `1` | none by itself: the tag's patches are held by more than one block, and nothing picks one |
| `error: integrity error: tag tags/<name> already exists` (`sync adopt-tag`) | `1` | the tag is adopted already |
| `error: sync adopt-tag requires <name>` | `2` | name the tag |
| `error: refusing to overwrite existing file at <path> (pass --force …)` (`sync build --output`, `sync accept --claims-out`) | `1` | choose another file, or pass `--force` |
| `error: unknown sync seal argument: --format` | `2` | `sync seal` has no `--format json`; the same holds for every subcommand that the `--format json` row does not list |

With `--format json`, `sync unaccept` prints a `refusal-v1` document for its three refusals (`unaccept-incomplete`, `unaccept-sealed`, `unaccept-not-accepted`), and `sync accept` prints one for the log refusals above (its id is `refused`).

The ways out of the parent refusal, by what the repository holds:

| the target ref | what is held | the message names |
|---|---|---|
| has no history yet | a local branch reaches the parent | `prikk branch create <ref> --from <branch>`, then seal again |
| exists, behind that history or on another line | a local branch reaches the parent | `prikk branch create <new-branch> --from <branch>`, then seal onto `<new-branch>` |
| has no history yet, or exists | no branch reaches it, but the claims for that history are accepted here | one `prikk sync seal <ref> --claim <id>` per claim, in lineage order, then the refused command again (or `sync seal <ref> --claims <file>` with the file `--claims-out` wrote) |
| has no history yet | the parent is held on no branch, and no held claim is about it | the commands that carry the branch it belongs to: `sync have`, `sync build`, `sync accept`, `sync seal`, then `prikk branch create <ref> --from <that-branch>` |
| exists | the parent is held on no branch, and no held claim is about it: the claim was made on another line of `<ref>` | a bundle and a merge in each direction: `bundle export --ref <ref>` on the other machine, `bundle import` and `merge --allow-no-audit --into <ref> --from remotes/<ref>` here, then the same the other way round |

### Output of `sync`

The text output of the subcommands that report:

```text
$ prikk sync accept ../ex/art.bin --claims-out ../ex/claims.txt
accepted sync artifact
patches: 2
blobs: 2
claims: 2
tags: 0
new objects: 6
author key material: 1 recorded (continuity only, not a trust decision)
  claim 2f20fc1d…: Unverifiable (ed25519-99ead69a6644b17d not adopted here -- its order is unattributed)
  …
wrote claim ids to ../ex/claims.txt
what it brought is in this repository's store from now on, sealed or not, and no command removes it: `prikk sync pending` lists what is accepted and not yet sealed, and `prikk archive export` leaves out of a copy what nothing reaches
$ prikk sync pending
pending (accepted, unsealed) patches: 2
  8f53b12e…
  e22dd561…
$ prikk sync seal heads/main --claim 2f20fc1d…
claim 2f20fc1d…: sealed 1 patch(es) into heads/main
  block id: 3a964ca6…
  heads/main RefState: 856a4ba4…
  claim signature: Unverifiable (ed25519-99ead69a6644b17d not adopted here)
materialized into the worktree: files written: 1, unchanged: 0, deleted: 0
```

`sync pending` also prints, in a repository of format 12, a `taken back here: N patch(es) …` line where work was taken back, and one `retired author key: …` line for each retired author key that has pending work. `sync unaccept` prints what was taken back and what it leaves:

```text
$ prikk sync unaccept 8f53b12e… e22dd561…
taken back: 2 patch(es) in 2 claim(s)
  …
what was taken back stays on this disk (`prikk verify` calls it unreached, as after `prikk uncommit`), and an archive made before this still holds it
the same work comes back when you accept an artifact that carries it (`prikk sync accept <artifact>`): the same one, or a later one from the same branch; keep the artifact if you may want it, and to keep the work away, do not accept from that branch, and look at `prikk sync pending` before you seal
```

`--format json` documents are `sync-accept-v1` (the counts the text prints, the objects written and merged, the signatures carried with each outcome against this repository's keys, and the file `--claims-out` wrote), `sync-pending-v1` (adds the claims that name each pending patch) and `sync-unaccept-v1`. Their fields are at [`sync-accept-v1`](../json.md#sync-accept-v1), [`sync-pending-v1`](../json.md#sync-pending-v1) and [`sync-unaccept-v1`](../json.md#sync-unaccept-v1). A `sync accept` refusal is `refusal-v1` and carries no count.

## `received`

```sh
prikk received adopt <remotes/heads/…> [--allow-non-fast-forward] [--format json]
prikk received remove <remotes/…> [--plan-only]
```

`received adopt` makes a received branch a local branch, with no file. `received remove` removes one received ref's own pointer from the received index. The objects the ref reached stay.

### `received adopt`

**It is the decision of `bundle import --adopt`, over history that is already here.** One function decides for both, so what `--adopt` refuses this refuses, for the same reasons: no adopted key for a state's signature, files changed here, queued work for the branch, a closed branch, a branch that has grown apart from the delivery. After a plain `bundle import` (or `archive import`) of a branch, `prikk trust maintainer add` and then `prikk received adopt remotes/heads/main` are the two commands that follow, and no file is needed.

**It publishes under this repository's own key.** A plain import keeps the history as received and **stores none of the sender's ref-log records** (*ref-log records: N carried, none stored*), so there is nothing to republish: the branch is published as a bundle without records is, with one `RefUpdate` signed by the maintainer key of this repository, over the states the sender signed. The note says so.

**Where this repository has no usable maintainer key,** the command refuses before it reads or writes anything and names the other ways: `prikk bundle import --input <file> --adopt` with a bundle made by `prikk bundle export --with-ref-log`, which publishes the sender's own records and reads no seed; or a key of your own: `prikk key generate --out <path> --role maintainer`, then the `prikk trust maintainer add` line it prints. (`prikk setup` is refused in a repository that exists; `bundle import --adopt` of a bundle without records says the same.)

The end state is that of `bundle import --adopt` of the same history **without records**: every object, the ref log and the pointer index are the same bytes; what differs is the trace of the received pointer this command removes and the import never wrote. After it the sender's next bundle, with records or without, advances the branch.

After a success the received pointer is removed, as it is after `bundle import --adopt` (`prikk received remove` is for the pointer of a branch that was not adopted). A refusal leaves everything as it was: the import lands the delivery beside as received and says why, and here the delivery is already received, so the command exits `1` and prints the reason, with the way on named by this command where the import's sentence says *run the import again*:

| said | what to do |
|---|---|
| *… has not adopted that key* | `prikk trust maintainer add --key-id <id> --public-key <hex>`, then `prikk received adopt remotes/heads/main` |
| *the worktree is not clean against heads/main* | restore those files (`prikk worktree-status` lists them), then `prikk received adopt …` |
| *the active WAL holds unsealed work for heads/main* | `prikk seal --allow-no-audit --ref heads/main`, then `prikk received adopt …` |
| *heads/main is closed here* | `prikk branch reopen heads/main`, then `prikk received adopt …` |
| *… both advanced from RefState …, so neither holds the other* | the answer is a merge, and the sentence gives the command: `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main` |

`--format json` prints `bundle-import-report-v1`, the import's own document ([JSON](../json.md#bundle-import-report-v1)): `object_count` is `0` (no file was read), `class` is `already-at-tip` and `published_with` is `own-key`. A refusal under it is a `refusal-v1` document with `"command": "received-adopt"`; its `refusal` is the id where the refusal has one of its own (`worktree-files-in-the-way`, `delivered-history-fails-verify`), and `refused` otherwise. The text leaves out the class and the chain, which are fixed values here (the delivery against itself); the JSON keeps them. `--allow-non-fast-forward` is the import's flag with the import's meaning.

Names: only `remotes/heads/<name>` is adopted. Anything else, and a name that is not received here, is refused with the sentence that says so. A run stopped by a kill is run again: the branch is published, the files are written or finished, and the pointer is removed. At some stops the command first refuses and names `prikk ref complete heads/main`; run that, and then it finishes. `received adopt` is swept at every write the way the importers are.

### `received remove`


### What `received remove` does

The received index is the container that `bundle import` and `archive import` write and that `cat`, `tree` and `extract` read at a bare `remotes/…` point. `checkout` refuses such a point in every mode.

Only the pointer goes. A block, ref state, patch or blob that nothing else reaches stays in the store, and no command removes it; the command says so when it runs. [Backup and Restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit) says how to get a store without it, including for an object over 256 MiB, and that a password in removed content has to be changed.

A real run saves the removal to the recovery log and prints the run id. `prikk doctor --recovery-restore <id>` undoes it as long as nothing has written to the same slot after the removal: a later, sound import of the same name makes the restore refuse, so the import is not discarded.

`--plan-only` reports the pointer's current target and writes nothing. It still takes the received index's lock while it reads, so that what it reports does not go stale against a writer.

#### What `verify` and `doctor` say of what stays

An object is unreached when no ref tip, no WAL record and no pending patch (with the blobs its operations name) reaches it. That includes the patch and blobs of a block that was rolled back or that `received remove` left, a patch accepted without a claim, and what a crashed or interrupted import left. `verify` lists every one in `unreached_objects` of the [verify report](../json.md#verify-report-v1), with `object_type` `block`, `ref-state`, `patch`, `blob` or `tag`. It is never a failure, and `verify` exits `0`.

- A patch, a blob or a tag that nothing reaches is counted in one `unreached content: N object(s) …` line, and `doctor` gives one `info` issue for them, `PRIKK-DOCTOR-UNREACHED-CONTENT`. Nothing was published under them, so there is no trust to check. The issue is in [Integrity](../integrity-recovery.md#doctor-issue-catalog).
- A block or a ref state that nothing reaches has a warning of its own, `PRIKK-DOCTOR-UNREACHED-OBJECT` for `doctor`. Its publication trust is not checked while nothing reaches it, and is checked again when something does.
- The `unreached objects: N` line of `verify` is the total of both.
- A block this version cannot read, because a path in its history is outside what this version accepts, and that nothing reaches, is a warning too: `verify` prints `warning: block <id>: state root not verified: …` and exits `0`, and `doctor` gives `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE`. `received remove` of the ref that reached it is the way out.
- When `verify` also reports a damaged object, its walk cannot read past it. Objects reached only through the damaged one are counted as unreached and their publication trust is not checked, so the count can include objects that are reached. `verify` still fails on the damage itself.

### Options of `received remove`

| option | meaning | default |
|---|---|---|
| `<remotes/…>` | the received ref whose pointer is removed; exactly one | required |
| `--plan-only` | report what would be removed, and write nothing | off |

### What `received remove` refuses

| refusal | exit | way out |
|---|---|---|
| `error: invalid name: ref heads/main is not a received ref; expected remotes/<name>` | `1` | name a ref that starts with `remotes/` |
| `error: precondition not met: no received pointer named remotes/heads/x -- nothing to remove` (also with `--plan-only`) | `1` | `prikk branch list --all` shows the refs; a pointer that is already removed needs nothing |
| `error: integrity error: received-ref index has a damaged entry; …` | `1` | the message names the way out: `prikk doctor`, or a copy of `.prikk/` made before the damage. [`compact --received-index`](repair.md#compact) refuses a damaged index too |
| `error: received remove requires a ref name: …` | `2` | name one ref |
| a lock held by a running command (`lock conflict`) | `1` | see [Waiting for a lock](../commands.md#waiting-for-a-lock) |

### Output of `received remove`

The text output has no JSON form: `--format json` is refused as an unknown argument, exit `2`.

```text
$ prikk received remove remotes/heads/main --plan-only
received would remove: remotes/heads/main (was 81aaef2b…)
received index: 1 -> 0 live record(s)
$ prikk received remove remotes/heads/main
received removed: remotes/heads/main (was 81aaef2b…)
received index: 1 -> 0 live record(s)
the received history stays in this repository's store, and no command removes it: `prikk verify` lists what nothing else reaches as unreached, and `prikk archive export` leaves it out of a copy. A password that was in it should be changed
recovery: saved as run 6b42e8a5… -- `prikk doctor --recovery-restore 6b42e8a5…` undoes this, if the slot it would overwrite has not changed since
```

## Size bounds on incoming artifacts

`bundle import`, `bundle preview`, `bundle verify`, `sync compare`, `sync build` and `sync accept` each read a file that comes from outside the repository. Each refuses a file over its size bound before it reads it, on the open file's own size, so nothing large is allocated to find out that it is large. The bound is enforced again while the file streams, so a false declared size is caught too.

A refusal names what was too large and its size, the bound in bytes and in the nearest binary unit, and where the bound came from and how to change it. It does not call the input malformed or persisted data, because an oversized file can be well formed.

```text
error: bundle at ../ex3/m.bundle is 3169 bytes, over the limit of 1000 bytes (1.0 KiB), set by $PRIKK_BUNDLE_MAX_BYTES -- change that variable to raise or lower it
```

The bounds, each set by the variable named beside it, except the have-list's, which are fixed:

| bound | default | applies to | set by |
|---|---|---|---|
| size of a bundle | 256 MiB | `bundle import`, `bundle preview`, `bundle verify` | `PRIKK_BUNDLE_MAX_BYTES` |
| objects a bundle declares | 100,000 | the same three | `PRIKK_BUNDLE_MAX_OBJECTS` |
| size of a sync artifact | 256 MiB | `sync accept` | `PRIKK_EXCHANGE_MAX_BYTES` |
| each count an artifact declares (patches, blobs, author keys, claims, tags) | 100,000 | `sync accept` | `PRIKK_EXCHANGE_MAX_OBJECTS` |
| size of a sync summary | 16 MiB | `sync compare` | `PRIKK_SYNC_SUMMARY_MAX_BYTES` |
| refs a sync summary declares | 100,000 | `sync compare` | `PRIKK_SYNC_SUMMARY_MAX_REFS` |
| size of a have-list | 64 MiB | `sync build --have` | fixed |
| patches a have-list declares | 100,000 | `sync build --have` | fixed |
| one object's encoded size | 256 MiB | the three bundle commands and `sync accept` | `--max-object-bytes`, else `incoming.max-object-bytes` |

A variable must hold a positive integer: text or `0` is refused, naming the variable. A count over its bound is refused as `malformed persisted data`, naming the count and the bound.

**The per-object bound** applies to everything that decodes objects from outside: `bundle import`, `bundle preview`, `bundle verify` and `sync accept`. It never applies to a repository's own `commit`. It measures an object's encoded size as it travels, its content plus a header of 69 bytes (text and binary files alike), and checks it on the length prefix before the object's bytes are copied or decoded. A file of N bytes therefore needs a bound of at least N + 69, a file of exactly the bound refuses, and the refusal names N + 69.

At 256 MiB, the same as the total bundle and artifact bound, the per-object bound acts only once you lower it. It is resolved in this order:

1. `--max-object-bytes N` on the command (`bundle import`, `bundle preview`, `bundle verify`, `sync accept`);
2. `incoming.max-object-bytes` in `prikk config` of the repository, which `bundle verify` does not read because it opens no repository ([`config`](start.md#config));
3. the default.

The bound is never taken from the input it bounds: nothing inside a bundle or an artifact can raise it, and nothing an import or accept writes can reach `.prikk/config`.

**How the bundle commands read a file.** They stream a regular file and do not buffer it whole, by different amounts, because each needs a different amount held while it works.

- `bundle import` keeps the file open and reads it in place, deciding on and writing one object at a time. Its memory follows about the largest single object, not the bundle (one 100 MiB object: about three times the object).
- `bundle verify` decodes one object at a time and keeps nothing past its turn. Its memory also follows about the largest object, a little less than `bundle import`, because it never writes (one 16 MiB object: about 2.3 times the object).
- `bundle preview` reads an object by seeking, and never keeps a decoded blob past the call that read it. For one object its peak is close to `bundle import`'s. A bundle that creates many files at once is different: the comparison holds each file's content once while it decides what changed, so the peak follows how much the bundle changes and not its size on disk (a mixed 158 MiB bundle peaked around 162 MiB, where `bundle import` and `bundle verify` peaked under 15 MiB).

A pipe or FIFO given to `bundle import`, `bundle preview`, `bundle verify` or `sync accept` cannot be read twice, so it is read into memory whole first. More memory figures are in [Current State](../current-state.md#what-scale-to-expect).

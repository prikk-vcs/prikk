# Commands: Share with others

## `bundle`

**`bundle import` classifies a delivery against the pointer it would replace, and `bundle preview` against that pointer and against the local branch,
in six classes:** `no-local-history` (nothing to compare against), `already-at-tip` (identical to
what is already there), `rollback` (the delivery is older than what is already there),
`fast-forward` (the delivery extends what is already there), `diverged` (both sides moved since a
shared point), and `does-not-connect` (no shared history at all). `bundle import --format json`
reports this as `"class"`, and beside it `"ref_state_chain"`: `"extends"`, `"older"`, or `"unrelated"` — how the delivery's own publication
history relates to the pointer it would replace, which can disagree with the class above (a
`fast-forward` by content can still be `"older"` in its own publication history). `bundle preview --format json`
reports the same two against the local branch (`local_ref`), `"class"` beside `"connectivity"`, which has five values (`already-at-tip` and `rollback` both read
`"already-included"` there), and reports the same two against the received pointer, as `"import_class"` and `"import_ref_state_chain"`.
- **A bundle or archive declares its sending repository's format, and the receiver checks it.** `bundle import`,
  `bundle preview` and `archive import` refuse an artifact from a repository of **format 8 or later** when the receiving repository is format 6 or
  7, before any object, journal or pointer is written: the message names both formats, `prikk format upgrade`, and that a prikk
  older than this one cannot open a format-10 repository (a plain upgrade moves a repository to the default format, 10). It is a precondition (exit `1`), not damage, and an upgrade followed by the
  same import succeeds. An artifact from a format-6 or format-7 repository is received by every format. A declared format this build
  does not know is refused by `bundle verify`, `bundle preview` and `bundle import` as `archive verify` does. That refusal is **not damage**: the file's checksum was sound and a
  different version of `prikk` may have written it, so the sentence says so (`… which this build does not know how to read; that is
  outside what this version … so this is not damage`).
  `verify` has no receiving repository, so it checks only the number.
  Every artifact from a format-8 repository declares 8, even one with only ASCII paths, **and so does one from a format-9, format-10, format-11 or format-12 repository** (the trust chain never travels, so
  nothing an artifact carries needs 9) (the declaration is the repository's, which
  costs nothing to read; the archive writer does not decode history). Under `--format json`, `bundle import`, `bundle preview` and
  `archive import` print a `refusal-v1` document for both refusals, with `"refusal": "repository-format-too-old"` for the first and
  `"refusal": "outside-version-rule"` for an unknown declared number (the table below); stderr and exit `1` are unchanged.
- **`bundle import` refuses a `rollback`, a `diverged` delivery, or one that `does-not-connect`,
  whenever a received pointer already exists for that name** — naming the class, exit `1` — unless
  `--allow-non-fast-forward` is given. A delivery with no existing pointer to replace, or one that
  is `already-at-tip` or a genuine `fast-forward`, is never refused on this ground.
- **`bundle verify`, `bundle preview` and `bundle import` (plain or `--adopt`) refuse a bundle that carries an object its own ref does not reach, or a block or ref-state with no
  maintainer signature, before the first write (0.70.0).** A ref reaches the ref-states of its chain and the attestations each requires, a tag and its block, the blocks of its
  history (parents and a merge's baseline), each block's patches, the blobs the patches name, and a checkpoint's blob and the content blobs its manifest names; where the walk meets
  an object the bundle leaves out and this repository holds, it goes on through that one. The refusal names the object, says that nothing in the bundle names it (or that it has no
  maintainer signature), that the file is damaged or was not made by `prikk bundle export`, and to ask the sender for it again; it writes nothing. Every bundle `prikk bundle export`
  makes passes (0.60.0 to 0.70.0, run). `bundle preview` and `bundle import`, with or without `--adopt` and whether or not anything advances, also refuse a new patch whose AUTHOR signature does not verify against the keys this repository
  holds and the keys the bundle carries, before the first write (a damaged carried key reads the same way: the sentence says *patch … whose author signature does not verify*); a signature with no
  key anywhere to check it against is not a failure, and a key id the bundle binds to a second key keeps its own refusal (`author-key-conflict`).
- **An `already-at-tip` delivery whose own publication history reads `"older"` writes every object
  it carries, but leaves the received pointer itself unchanged, and exits `0`.** The content is
  identical either way, and moving the pointer backward would only make its own publication
  history read incorrectly later; the text form says plainly that the pointer was left as it was.

**`bundle import --format json`: `bundle-import-report-v1`.** On success it carries the same
fields the text form already prints — `ref_name`, `ref_state_id`, `object_count`,
`written_object_count`, `merged_object_count`, `dropped_signatures` (each
`{"object_type", "object_id", "key_id", "reason"}`, the same four-field shape `archive import`'s
own `prepo-import-report-v1` already uses for this type), `recorded_author_key_count` — plus
`class` and `ref_state_chain` (the same names and values as `bundle-preview-v1`'s own fields,
above) and `pointer_updated` (`false` only for the `already-at-tip`-with-`"older"` case just
described, which writes every object but leaves the pointer itself untouched).
- **On a refusal, `bundle import --format json` prints a `refusal-v1` document** (the same shape
  `extract`'s own `refusal-v1` uses, see below) with `"command": "bundle-import"`, to stdout, on
  stderr and the exit code otherwise unchanged. The three refusals above are `"refusal"`: `"rollback"`, `"diverged"` and
  `"does-not-connect"`; the two described further below are `"forged-publication-signature"` and `"outside-version-rule"`; a format the
  receiver is too old for is `"repository-format-too-old"`; a damaged or cut bundle is `"input-undecodable"`, and the other ids are those
  every command shares (*Every command with a JSON form prints `refusal-v1`*, below). `"reason"` is always `null`.

**`bundle export --with-ref-log` (0.70.0) carries the sender's own signed ref-log records, one for each state of the branch.** The bundle's
manifest then names the scope `single-ref-with-ref-log`, and the records travel after the objects in the same list. Without the flag the
bundle is byte for byte what it was. A branch only: a tag is refused. A state whose record this repository does not hold (an interrupted
publication) refuses the export before anything is written, naming `prikk ref complete <ref>`, which the sender runs, since it holds the
key. `bundle verify`, `bundle preview` and `bundle import` say how many records the bundle carries (`ref-log records:` in the text,
`ref_log_record_count` and `manifest.scope` in the JSON), (`object_count` counts objects, not the records, which `ref_log_record_count` counts beside it; `ref_state_count` says how many states the bundle carries, and `ref-log records: K carried, for K of N states` says when a bundle has records for some only), and **a plain `bundle import` stores none of them and moves no branch**: the
history lands under `remotes/` as it always did. A bundle whose records contradict their own RefStates (a record for another ref or for a
state the bundle does not carry, two records for one state, an unsigned record, a field that disagrees), or that carries records under the
scope that does not declare them, is refused whole by all three commands. **prikk 0.69.0 and older refuse a `--with-ref-log` bundle outright**
(`bundle manifest declares unknown scope tag 1`) and write nothing; that refusal reads like damage and is not.

**`bundle import --adopt` of a bundle that carries those records advances a branch the receiver already holds (0.70.0).** The delivery must extend the
local tip: the tip is a state of the delivered chain, every state after it is signed by an adopted maintainer key, and so is the record for each of them,
and the history replays. The records are then published **unchanged**, so no seed of the receiver's is read (**except** where a delivery whose tip block holds the branch's own moves the branch by one state of its own, below) and a repository with no key of its own
(a forge) can follow a branch. A bundle with no records is published under the receiver's own key, **for an existing branch as for an absent one**, and the two are never mixed in one
import; a receiver with no key that can sign is refused before anything is written, with a sentence that names asking the sender for `--with-ref-log` first
and `prikk setup` second. A delivery that both advanced from a shared state, shares no state, is signed by a key not adopted here, has a record signed by
one, meets unsealed work for the branch, a dirty worktree, a closed branch, or would close the current branch, **lands under `remotes/`** with the
reason and the way out, and moves nothing. **Every way out is chosen by whether this repository has a maintainer key that can sign here** (one
configured, with its seed, and adopted here): `prikk merge`, `ref complete` and `branch reopen` sign, and a repository with none is told what the
sender does, or plainly that nothing here can. A branch that already holds the bundle's tip, or a state that contains it, has **nothing to adopt**, and no
`remotes/` pointer is written. **An adoption removes the received pointer `remotes/<ref>` when the adopted chain contains its state, or when the branch holds every block the pointer names** (0.71.0: it then says nothing the
branch does not); one that names a block the branch lacks stays and is named. **A delivery replaces a received pointer with no flag when the local branch holds every block the pointer names** (0.71.0); `--allow-non-fast-forward` keeps its one meaning, and the refusal says it: the pointer holds work the local branch does not (merge it first).

**A delivery whose tip block holds the branch's own tip block moves the branch (0.71.0).** The delivery does not reach the local tip, but its tip's block holds the local tip's block (through any parent: a merge made on the other machine holds this machine's work). `bundle import --adopt` then moves the branch to it by **one state of its own**:

- **What it publishes:** one new state after the branch's last, signed with this repository's maintainer key, by the path every publication takes. A bundle that carries records reads no seed otherwise; here the key is opened for this one state.
- **Only when all of this holds:**
  - every new Block and every delivered state is judged as an adopting import judges it (one unadopted, unsigned or retired signature anywhere in them, a side parent of a merge included, moves nothing);
  - the advance check of `delivered-history-fails-verify` passes;
  - neither the local branch nor the delivery's tip is closed (a close is never undone);
  - there is no queued work for the branch, and the worktree rule is today's;
  - this repository has a maintainer key that is adopted here. **A repository with no key cannot sign it: the sentence it had stands.**
- **What it says:** *heads/main: moved to block B (it holds yours: A), published with your own key as one new state*, and that the sender's chain is not published here and no `remotes/` pointer is written for it. The two chains stay two and the blocks are one, so every later delivery between the two is again this one state, never a refusal.
- **What it leaves alone:** a delivery whose tip block is the branch's own is nothing to adopt and writes nothing (what this import wrote, sent back, is that: no ping-pong); one whose tip is behind the branch, or beside it, moves nothing. `archive import --adopt` does not do this, and a plain `bundle import` never moves a branch.
- **Where to read it first:** `bundle preview --adopt` says it in text (*would land: heads/main (a local branch, moved to block B (it holds yours: A), published with your own key as one new state)*) and in JSON (`import_adoption.moved_to_block`, `import_adoption.held_block`, `import_adoption.sender_ref_state`, `null` where the branch would not move so; `advanced_states` is `0`). `bundle import --format json` has the same three as `moved_to_block`, `held_block` and `sender_ref_state`.

**An adoption that extends the branch is not judged against a received pointer** (it writes none), so
a stale `remotes/<ref>` does not make it need `--allow-non-fast-forward`. **A delivery that both advanced from a shared state, and that holds neither tip, is joined by a merge on one side**: a merge adds a state to the chain of the repository it is made in. Since 0.71.0 the other repository, **if it has a maintainer key of its own, takes that merge the way described above** (the branch moves to a block that holds its own); a repository with none cannot sign it, and for that case the sentence names the order: with a key, merge here, then the other maintainer adopts this repository's
`--with-ref-log` bundle in a new repository and works from it; without one, the other maintainer does that in a new repository, merges there, and sends a
`--with-ref-log` bundle, which this repository adopts. A dirty worktree names *restore those files* only, where this repository cannot sign.
`bundle preview --adopt` says the same, in one line: where the delivery lands, and how many states it advances and by what it is published
(`import_adoption.advanced_states`, `import_adoption.published_with`); the received-pointer class line is printed only when it lands as received. Where the branch already holds the delivery it says *bundle import --adopt of this delivery: heads/main: nothing to adopt*, with the reason under it, and no class line.
**A `bundle import --adopt` that was stopped is finished by the same import again, files included:** where the branch is the current branch and holds the bundle's tip (or is ahead of it), the import writes the files a stopped run did not write, and says *nothing to adopt* (or *finished the interrupted publication, with the sender's records* where it also finished the publication) and *materialized into the worktree: …*; where you changed one of the files since, it writes none of the files (a publication still to finish is finished), exits `0` and names the way (*for each of these files that you changed, keep a copy of your changes elsewhere and put the file back as heads/main holds it (`prikk cat --path <path> --ref heads/main --output <path> --force`; a file moved aside reads as missing, and the next run refuses it, unless heads/main has no such file), then run `prikk branch switch heads/main`*).

**A file the stopped import itself wrote is not a change of yours, whatever the delivery did to it** (created, edited or deleted): the same import again finishes the files, and only a file that holds something else than the stopped run left is named *modified*. **A file or a link where the delivery needs a directory** (`d` a file, the delivery holding `d/x.txt`) is refused before the first write, in `bundle import --adopt` and in `bundle preview --adopt`, naming it: *d/x.txt (it needs d to be a directory, and that is a file here); move them aside before adopting heads/main*. **`bundle import --adopt` of a tag**, with no key of the receiver's, says that a tag is not adopted and names the import without `--adopt` (it keeps the tag as `remotes/tags/<name>`); it does not name `--with-ref-log`, which `bundle export` refuses for a tag. **A delivery that closes the current branch**, in a repository with no maintainer key and no other branch, says that making a branch signs a state and whose command that is.

**`bundle import --adopt` lands a delivered branch as a real local branch, under the same conditions
`archive import --adopt` holds.** A bundle carries RefStates, and no RefUpdates unless it was made with `--with-ref-log`: so adoption is by the receiver's
own signature, never by trusting the sender's, or, for a bundle with the sender's signed ref-log records, by those records and no key of the receiver's:
- **What is checked, before the first write.** Every RefState in the delivered chain (the tip and each
  predecessor, carried by the bundle or already held) must carry a MAINTAINER signature by a key this repository
  has adopted, through the predicate `verify` uses, and the oldest must have no predecessor. The receiver's own
  maintainer key (the one `--adopt` signs with) must be adopted here too (a bundle made with `--with-ref-log` is
  published by the sender's own records instead, and reads no key of the receiver's). The ref must be absent as a
  local branch, or a branch the delivery extends (above); no queued work may own the name, and a non-fast-forward
  against a received pointer of the same name refuses unless `--allow-non-fast-forward` is given. When the branch is the current branch, a dirty worktree or a
  file in the way of the block's files refuses. Each of these leaves nothing written.
- **What it writes.** The receiver signs a `RefUpdate` over each delivered RefState, oldest first (the shape
  `ref complete` writes; for a bundle made with `--with-ref-log` the sender's own records are published instead), so the local ref log reads as a published branch; the original signers stay on the
  RefStates; no MAINTAINER key is trusted by the import. **No `remotes/` pointer is written for an adopted
  branch.** When the adopted branch is the current branch it is materialized into the worktree (`materialized
  into the worktree: files written: N, unchanged: M, deleted: K`).
- **A delivery that cannot be adopted is not refused for that**: it lands under `remotes/<ref>` exactly as
  without `--adopt`, and the report says why in a typeable sentence (`not adopted: …`): a local branch of the
  name exists that the delivery does not extend (`prikk merge --allow-no-audit --into heads/<name> --from remotes/heads/<name>`, or `prikk setup <new-dir>`), a signer this repository has
  not adopted (`prikk trust maintainer add --key-id <id> --public-key <hex>`), a signature that does not
  verify (`prikk verify`), a chain the bundle and this repository do not hold in full, or a ref that is not a
  branch (tags stay received).
- **`--format json`** adds `landed_as` (the local branch when adopted, else the `remotes/` name), `adopted`,
  `remote_reason` (why it was not adopted, or `null`), `advanced_states` and `published_with` (how many states it published, and with the sender's records or your key),
  `removed_received_pointer` and `kept_received_pointer` (the received pointer an adoption removed, or left because the adopted chain does not contain it),
  `moved_to_block`, `held_block` and `sender_ref_state` (set when the branch moves to the delivered block because that block holds the branch's own tip) and, for the current branch, `materialized_into_worktree`
  and `materialized_*` counts, the names and meanings `archive import --format json` carries per landing; each field is in [JSON output](../json.md#bundle-import-report-v1).
  Additive within `bundle-import-report-v1`.
- After an adoption, `branch create --from <block id>` and `tag create --target <block id>` work at any block of
  the adopted history, because a local branch now reaches it.

**The `refusal-v1` ids of the exchange commands** (`"reason"` is `null` for all of them; `"message"` is stderr's text without its
`error: ` prefix; stdout holds that one document and nothing else):

| `refusal` | `bundle import` | `bundle preview` (*listed*: in `import_refusals[].id`; *yes*: a `refusal-v1` document) | `archive import` | meaning |
|---|---|---|---|---|
| `rollback`, `diverged`, `does-not-connect` | yes | listed | yes | the delivery's relation to the existing received pointer, without `--allow-non-fast-forward` |
| `forged-publication-signature` | yes | listed | yes | a delivered tip's MAINTAINER signature names an adopted key and does not verify |
| `outside-version-rule` | yes | yes | yes | a path this version's rule refuses, **or a repository format number this build does not know**: a different version of `prikk` wrote it, and it is not damage |
| `repository-format-too-old` | yes | yes | yes | the artifact comes from a repository of format 8 or later, or carries a non-ASCII path whatever it declares, and this one is format 6 or 7; `prikk format upgrade` moves it, and nothing was written |
| `delivered-history-fails-verify` | yes (`--adopt`: an advance, **and from 0.71.0 a first adoption**; `archive import --adopt` of a ref new here; `merge` of a received branch) | listed (`would refuse`, with no *applies cleanly* beside it) | yes (`--adopt` of a ref new here) | 0.70.0: an object the advance brings (a Block reachable from the new tip and not from the branch's own, with its Patches and checkpoints) would fail `prikk verify` there; the message names the object and `verify`'s reason, and nothing was written or stored. **0.71.0:** the same check, with no base, judges a first adoption and an archive's adoption of a ref new here, and a `merge` judges what it takes from a received branch (every Block the received branch reaches that the branch merged into does not); the message names the way that still reads the files: the same import without `--adopt`, then `prikk extract --ref remotes/<ref> <dir>` or `prikk cat --ref remotes/<ref> --path <file>` |
| `worktree-files-in-the-way` | yes (`--adopt`) | listed (`--adopt`) | yes (`--adopt`) | files the current branch does not track are where the write would put its files (0.67.0); the message names them, and nothing was written |

`bundle preview` has `"command": "bundle-preview"`. `repository-format-too-old` is true of the receiving repository's state, so the
sentence beside it names the command that changes the state. Every other refusal of these commands (a damaged artifact, a digest
mismatch, an author-key conflict, and so on) prints a document too, with an id every command shares (`input-undecodable`, `input-not-found`, `lock-conflict`, or the fallback `refused`: *Every command with a JSON form prints `refusal-v1`*, below).

**`bundle import` and `archive import` refuse a forged MAINTAINER signature on any Block or RefState
they would admit, before anything is written.** A signature that names a key id this repository has
adopted but does not verify against that key (a forgery, or another maintainer who happens to use the
same key id) refuses the import — checked on every Block and RefState the delivery carries, not
only its tip, each once — with the same check `verify` and `seal` apply to publication objects
(`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`). The message names both possible causes and a route
for the honest one: the sending maintainer signs under a distinct key id (`prikk key generate --out
<path>` makes one, pointed at by `PRIKK_MAINTAINER_SEED_FILE`; on Windows `prikk key generate`, saved as it prints), and the
receiving repository adopts that id with `prikk trust maintainer add --key-id <that id> --public-key
<its public key>`. Two installations that share the legacy default id `maintainer` ([a seed with no key-id file](../release-compatibility.md#what-older-releases-left)) refuse a
delivery between them here instead of importing and failing a later `verify`. A signature
by a key this repository has never adopted is a different condition
(`PRIKK-TRUST-PUBLICATION-UNTRUSTED`) and is not refused: that history still imports, untrusted, and
the way to gain trust in it is `trust maintainer add` followed by an ordinary `verify`. Under
`--format json`, the refusal prints the `refusal-v1` document described above, with `"refusal":
"forged-publication-signature"`.

**`bundle preview` reports each sealer's own publication-trust outcome, additively.** Alongside
the existing `"sealed_by"` field (a plain list of signing key ids, reported but never trusted,
unchanged by this), an additive `"sealed_by_signatures"` field lists the same signatures with an
`"outcome"` for each: `"sound"` (the key is adopted and the signature verifies), `"unverifiable"`
(the key is not adopted by this repository at all), or `"invalid"` (the key is adopted, but the
signature does not verify — the same condition `bundle import` refuses on). This is reporting
only, exactly like `"sealed_by"` itself — `bundle import` is still the only thing that acts on it.
The outcomes are for the signatures on the delivered tip, so a `sound` here does not by itself mean
the import will admit the delivery; the next paragraph is what answers that.

**`bundle preview` lists every refusal `bundle import` of the same delivery would raise, in the import's own order.** The import and the preview run **one decision**: the import takes its locks, runs it, raises the first refusal it lists and
applies the rest; the preview runs it with no lock and prints them all. So a preview takes the import's decision-changing flags (`--adopt`, `--allow-non-fast-forward`, `--max-object-bytes`; `--ref`
only chooses which local ref the impact report compares against, and `--format` only the presentation), and answers for exactly the import that
follows with the same arguments. An additive `"import_refusals"` array (the schema stays `bundle-preview-v1`) is `[]` when the import
would admit the delivery. Otherwise each entry is `{"id", "message", "object_type", "object_id"}`, in the order the import meets them, and `message` is the sentence the import prints:
1. an **admission** refusal of an object, found in the import's first pass: `forged-publication-signature` (a held Block or RefState re-sent with an extra MAINTAINER signature by an adopted key that does not
   verify), or `admission-refused` (the signature-count bound, an AUTHOR signature that does not verify), or `store-refused` (the store would not write the object: the same id with a different envelope, an envelope the repository format rejects);
   the first of these in the bundle's own order;
2. **`author-key-conflict`**: a key id the bundle carries that conflicts with one this repository has recorded (a failure to read this repository's own author keys is not this: it is listed as `refused`, as is a damaged container at 1);
3. the **delivery-class refusal** (`id` is `rollback`, `diverged` or `does-not-connect`; `object_type` and `object_id` are `null`), lifted by `--allow-non-fast-forward`;
4. **`forged-publication-signature`, on a new object** (listed once: not again if the same refusal is already at 1);
5. **`worktree-files-in-the-way`** (0.71.0; listed as `adoption-refused` before), with `--adopt`: a file is in the way of the tip; and **`adoption-refused`**, with `--adopt`: the queue owns the branch name, the receiver's maintainer key is not adopted here, and the rest of `bundle import --adopt`'s hard refusals.

**0.71.0: the id a refusal has in the preview is the id it has in the import.** `bundle import --format json` prints every id the preview lists in its `refusal-v1` document (`refusal`): `rollback`, `diverged`, `does-not-connect`, `forged-publication-signature`, **and, since 0.71.0, `author-key-conflict`, `admission-refused`, `store-refused` and `adoption-refused`** (0.70.0 printed the sentence under the fallback id `refused` or `damaged-repository`), and **`worktree-files-in-the-way` for a file in the way of `--adopt` is the id the preview lists as well** (0.70.0 listed it as `adoption-refused`; `adoption-refused` stays for a hard adoption refusal that has no id of its own: a queue that owns the branch name, a receiver whose maintainer key is not adopted). **`archive import` prints the same ids for the same refusals** (`author-key-conflict`, `admission-refused`, `worktree-files-in-the-way`, the class ids, `forged-publication-signature`), and a new one, **`archive-not-consistent`**, where the archive is not what `prikk archive verify` accepts (a signature that does not resolve, a damaged record): stage 0 finds it before any object is written, and 0.70.0 printed `refused`. The sentences are the ones printed before, with `precondition not met:` where they said `integrity error:` for a refused delivery. The text form prints one
`bundle import of this delivery would refuse: <id>` line per entry, the sentence indented under it, and nothing when the list is empty. It is a list because one refusal can hide another:
a class refusal is lifted by `--allow-non-fast-forward` and a signature refusal by nothing, so a user who passes the flag meets the next entry.
With `--adopt` the report also carries `"import_adoption"` (`null` without the flag, and when a refusal above stops the adoption): `{"adopted", "landed_as", "reason", "advanced_states", "published_with", "moved_to_block", "held_block", "sender_ref_state"}`, where `bundle import --adopt` would land the delivery
(`heads/<name>` as a local branch, or `remotes/<name>` with the reason it was not adopted); the text form prints it as
`bundle import --adopt of this delivery would land: <ref> (<how>)`, where *how* says what the landing is (a local branch that is advanced, moved to a block, or already holds it) or `not adopted`; where there is nothing to adopt it prints `bundle import --adopt of this delivery: <ref>: nothing to adopt`.

**What the preview does not do.** `bundle preview` reports every refusal the first pass of `bundle import` raises, **against this repository as it reads it now**; it does not run the second pass's per-object checks (a
frame that changed since, an I/O failure while writing), and a writer that acts between a preview and the import can change the answer (the import holds its locks; the preview takes none and writes nothing).
- **A structurally invalid delivery** (a malformed bundle, a missing object, an object over a bound, a receiver older than the bundle's declared format) makes the preview itself fail, with the import's own sentence and a non-zero exit,
  rather than appear as an entry.
- **`--adopt` on a preview does not read your signing seed.** It takes the maintainer key id you have configured (the key-id file or `PRIKK_MAINTAINER_KEY_ID`) and judges it against the adopted keys; `bundle import`, which signs, is what proves that
  key id is the seed's. A seed file that is absent is reported with the import's own sentence.
- **Two walks remain:** the decision (`bundle import` and `bundle preview`) and `bundle verify`'s, which has no repository and nothing to decide.
- **Cost.** The decision's memory is the import's (flat, about 12 MB); the preview's own peak follows the content, because it replays the delivery to report its impact.

**`bundle preview --ref remotes/<name>` resolves what was actually received at that name.** A
`remotes/…` name answers against the received pointer held under that exact name; if none is held
there, the command refuses by name rather than reporting a misleading "no local history" answer. A
`heads/…` or `tags/…` name is unaffected. `bundle preview` also always reports, in two additional
fields (`"import_class"` and `"import_ref_state_chain"`), the classification `bundle import` of the
identical delivery would actually make — against the received pointer this repository would
actually write to, which is not always the same name a `--ref` comparison asked to inspect. These
are additive and distinct from `"class"`/`"ref_state_chain"` above, which answer only the `--ref`
comparison.

## `archive`

**`archive import` applies the identical classification and refusal to its own landings, plus
`--adopt`.**
- **A received landing** (the default, and `--adopt`'s own fallback for a ref it did not adopt)
  classifies against the received pointer of the same name and refuses a `rollback`, a `diverged`
  landing, or one that `does-not-connect`, naming the class, exit `1`, unless
  `--allow-non-fast-forward` is given — the same three names and the same flag `bundle import`
  uses. A landing with no existing pointer to replace, or one that is `already-at-tip` or a genuine
  `fast-forward`, is never refused on this ground, and an `already-at-tip` landing whose own
  publication history reads `"older"` leaves the received pointer itself unchanged, the same as
  `bundle import`.
  Every planned landing is classified against the local repository before anything is written at
  all, not only after every carried object has already landed, so a refusal leaves the repository
  exactly as it was found: no object written, no unfinished import record behind. A refusal raised later, once the import has written its first
  object (a file that changed since the check: *the archive changed while it was being imported*), cuts the import back itself before it exits,
  and leaves the repository as it was found; a kill during that cut leaves the unfinished import record. Resuming an
  interrupted import (after a real crash, say) still works the same way, and still catches the
  rarer case of the pointer moving again in the gap before the resume.
- **`--adopt` also checks the received pointer already held at the name a ref would otherwise land
  under** (`remotes/<ref>`), before adopting it as a real local branch. The same three classes
  refuse the same way, under the same flag. When the flag lets the adoption through anyway, the
  landing's own `"remote_reason"` names the class, even though adoption itself succeeded — the one
  case this field carries something other than why a ref fell through to `remotes/` instead of
  being adopted. When a local branch of that name already exists, `--adopt` lands the delivery as
  `remotes/<name>` instead, classified against the received pointer only (often `no-local-history`), and the report says that a local branch of the name exists, that adopting onto it is not done, and where the history is kept. The
  local branch is neither compared nor moved, and the class id is unchanged.
- **`--format json` reports the same classification `bundle import --format json` does.** Each
  entry in its own `"landings"` array carries `"class"` and `"ref_state_chain"` (the same names and
  values described above, for every landing, not only a refused one), and a refusal prints the
  same `refusal-v1` document described above, with `"command": "archive-import"`.

**`archive export` leaves out what nothing reaches (0.71.0).** *Reached* is `verify`'s own walk: every local ref's state, every received ref's, accepted work not yet sealed, and what the trust chain names (a retirement's point); a tag is reached when a reached ref-state names it. Claims and attestations travel. What `verify` lists as `unreached_objects` is left out, and so is the earlier of two records of one block or ref-state (`verify` judges the later); the export prints `` left out: N object(s) that nothing reaches (kinds); `prikk verify` lists them; a copy of .prikk/ keeps them `` (only when N is not 0), `` accepted, not sealed: N patch(es) are carried; `prikk sync pending` lists them `` (only when N is not 0) and, in `--format json`, the `left_out` object. **The filter applies only when the walk finished and nothing it relies on is damaged.** What `verify` calls a leftover of a stopped write (half a record at the end of a container, or bytes between records that a later write overran) is not damage: it does not stop the filter and it is not carried. What `verify` calls failed (a record that does not parse and that the object index names, an index entry whose record is not there), an object that cannot be read or is named and not held, a pointer or index file that cannot be read or disagrees with the ref log, or a received index whose file is gone while a ref-state nothing reaches is held, leaves nothing out: the sections are what 0.70.0 wrote, and the export prints `not filtered: <why>. This archive carries everything the repository holds, so content that was taken back (…) may be in it`. What only the trust chain names and this repository was never given (a retirement's point on a branch that is not sent to you) is not a hole, unless a container holds a record of it that the object index lost. **Two things an append-only file cannot say**, and the export says so in a `note:` line (JSON: `left_out.cautions`) while it filters: a received index that ends in a partial record, or that holds no ref when no `received remove` emptied it **or** when a ref-state nothing reaches is left out that no `received remove` took away (a remove's run in the recovery log names the pointer it took away; one that was cleared names nothing), while a ref-state nothing reaches is left out. A stopped import leaves exactly those bytes, so does a received index that lost its records; if a received branch is missing from the archive, it was named there. No format change: a release from 0.60.0 reads the archive.

**`archive export` refuses for an object over 256 MiB, even when nothing reaches it** (after `uncommit`, say): ``export refuses: the blob container holds a record (position N) declaring more than the per-object bound of 268435456 bytes -- `archive import` would refuse it too; this repository cannot be archived as is``. What works is `bundle export --ref <branch>`, then `bundle import --adopt` in a new repository: see [backup and restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit).

**`archive import` and `archive verify` refuse a `Patch` whose own operations do not decode,
before anything is written** — the identical check `bundle import`'s own admission runs. All three
commands apply the same check, so a change `bundle import` would refuse is refused by
`archive import`/`archive verify` too, never landed or reported as internally consistent.

**One case is held, not refused: a carried `Patch` outside this version's path rule that no ref the archive carries
reaches.** An archive written by 0.70.0 or earlier carries every stored object, so the backup of a repository whose `received remove` left such a patch
unreached carries it too, and that repository's own `verify` passes (since 0.71.0 `archive export` leaves such a patch out). `archive verify` and `archive import` judge the patch by
the same rule `verify` does: reached by a carried ref, it refuses the archive as above; reached by nothing, it is admitted and held
as an unreached object, with a `warning: patch <id>: a path in it is outside what this version …` line saying that nothing the archive
carries reaches it, so it is held as an unreached object and this is not a failure (and `"unreached_outside_version_rule":
["<id>"]` in `--format json`), and the receiving repository's `verify` then passes with the warning for the block, as the
source's did. Damage (an empty path, say) is never held.

**`archive verify` reports each carried maintainer key's real status in the receiving repository.**
Both the text form and `--format json`'s `"status"` field carry one of four fixed strings, computed against the repository `archive verify` runs from, never against the
archive's own carried trust policy: `"adopted"` (the same key id and the same public key are
already adopted here); `"carried, not adopted"` (this key id is not adopted here at all);
`"carried, conflicts with an adopted key"` (this key id is adopted here, but under a *different*
public key); or `"carried, not checked against a repository"`, for either of two cases: `archive
verify` is run outside any repository at all (silent, with nothing to check against), or a
`.prikk` is present but could not be read — a corrupted `FORMAT` marker, or a corrupted
trust-policy container — which also prints exactly one line to stderr naming that a repository is
here but unreadable. This is reporting only — the archive's own internal-consistency check, and its exit code, are
unaffected either way, exactly as for the existing carried-key listing this refines; trust remains
the receiver's own adopted set, never the archive's.

## `sync`

**`sync seal` judges a claim against the target ref's own history.** A claim's patches count as
already sealed (`claim <id>: <ref> was already fully sealed -- no-op`) only when a block reachable
from `<ref>`'s current tip carries them; a block some other ref sealed does not count, so the line is
never printed for a ref that does not hold the patches. And a claim whose `parent_block_ids` name a
block that `<ref>`'s tip does not reach is refused before anything is written, whole batch included:
sealing it would put the patch on whatever the tip happens to be and drop the history the claim was
made on. The refusal is `error: precondition not met: sync seal <ref>: claim <id> builds on block
<id>, which <ref> does not reach (<ref> has no history yet | is at block <id>) …`, exit `1`, with no
`refusal-v1` document (`sync seal` has no `--format json`), `.prikk` unchanged, and a way out: when a
local branch reaches that block, `prikk branch create <ref> --from <branch>` (for an unborn `<ref>`)
or `prikk branch create <new-branch> --from <branch>` and seal onto it (for a `<ref>` that exists but
is behind that history or on another line); when no local branch does but the claims for that history are
already accepted here, those claims in lineage order, one `prikk sync seal <ref> --claim <id>` per
claim, then the refused command again; when neither is held, the commands that carry the branch it
belongs to first (`sync have`, `sync build`, `sync accept`, `sync seal`), then `prikk branch create
<ref> --from <that-branch>`. "Reaches" is judged by patch, because block ids differ between
repositories by design: a parent counts as reached when its id is in the tip's history, or when every
patch of its own ancestry that this repository can name (from the block when held, else from the
claims held for it) is already in the tip's history. A parent that is neither a held block nor the
subject of a held claim cannot be judged and is not reached. A batch that carries a branch's whole
chain, in a file, onto an unborn `<ref>` seals it claim by claim and passes, since each claim's
parent is the one before it.

**`sync accept --format json`: `sync-accept-v1`.** One document says what the delivery did: the counts the text prints, the objects written and merged, the signatures carried and each one's outcome against this repository's keys, and the file `--claims-out` wrote. Every field is in [JSON output](../json.md#sync-accept-v1). **A refusal is `refusal-v1` and carries no count.**

**`sync pending` and its own `--format json`: `sync-pending-v1`.** `sync pending` lists patches
this repository holds that are named by a held recognition claim and named by no held Block:
patch objects present, minus those any held
Block's own `patch_ids` names, intersected with those a held claim's own `patch_ids` names. A
patch sealed by a held Block is excluded whether or not any ref — local or received — still
reaches that Block: a rolled-back block, or one a `received remove` orphaned, still excludes its
own patches, since the Block object itself, not any ref pointing at it, is what this listing
subtracts. This is a listing-only membership: `sync seal` is unchanged, still sealing a claim's
patches into this repository's own history regardless of what this listing shows.
`--format json`'s one document, `sync-pending-v1`, adds the recognition claim(s) naming each pending patch; its fields, the order of `patches[]` and `claims[]`, and what each `signature.outcome` means are in [JSON output](../json.md#sync-pending-v1). **The text form is the count line, one id per line, and, in a repository of format 12, a line `taken back here: N patch(es) …` where work was taken back and one `retired author key: …` line for each retired key with pending work.**
**Reading a point: `tree`.** `tree` lists the files present at a point — a ref, or a bare block id — with
each one's mode, exact size and whether it is text or binary, by the same classification `checkout
--patch-plan --format json` reports. It reads received refs. Without `--ref` it lists the current branch,
and an unpublished current branch lists nothing, exit `0`; an explicit absent ref refuses. `--prefix`
filters by whole path components, and a file is read only when it is listed. `--format json` is
`tree-listing-v1`. See [Reading a point](read.md#tree).

**`sync accept` and the work it brings back (0.72.0, format 12).** When the artifact holds a claim that `prikk sync unaccept` took back, `sync accept` writes the *accepted* record **after the objects, also when no object is new**, and says so (`accepted again: N claim(s) … are pending again (nothing in this artifact was new: …)`; `accepted_again_claims` in `--format json`). **Before its first write** it reads the log of work taken back, and over an incomplete record at the end of it refuses and names `prikk doctor --repair-tails`; over a log that is damaged or missing it refuses and names `prikk doctor --unaccept-all --plan-only`. **It still never adopts a key, a transition or a retirement from an artifact.**

**`sync unaccept <patch-id>... [--format json]` (0.72.0, format 12) takes accepted, unsealed work back: exactly the patches named, or nothing.** The ids given, together, must be all the patches of every claim that holds any of them, and of every pending claim that builds on those; otherwise it **refuses (`unaccept-incomplete`, exit 1), names what is missing and why** (*it is in the same claim*, *in another claim that holds a patch you named*, *in a pending claim that builds on work you named*), **and prints the whole command that works**, which does when run as printed. An id that was taken back before counts as named and changes nothing; if every id is of that kind it prints `taken back: 0 patch(es) in 0 claim(s)` and exits `0`. A patch that a sealed block names is refused (`unaccept-sealed`; the sentence names the branches and `prikk rollback-draft`), and any other id is refused (`unaccept-not-accepted`) naming `prikk sync pending`. The work is recorded in one log (`.prikk/unaccepted.container`), one record for the whole command (at most 65,536 claims; a command that names more refuses before it writes), so a stop leaves all of it or none of it. **It says** what was taken back; that the patches, blobs and claims **stay on this disk** (`verify` calls them unreached, as after `uncommit`) and that an archive made before still holds them; and that the same work comes back when you accept an artifact that carries it (`sync accept`: the same one, or a later one from the same branch, which carries the earlier work it builds on), **so keep the artifact if you may want it, and to keep the work away do not accept from that branch and look at `sync pending` before you seal.** Who learns of it: `sync pending` (the patches leave its list and one last line, `taken back here: N patch(es) …`, says how many are held and no longer accepted; `taken_back_patches` in JSON), `sync seal --claim` (refuses a claim taken back, naming accepting again), `verify` (the patches are unreached), `archive export` (leaves out the patches, the blobs and the claims, and counts the claims: `left out: N claim(s) of work taken back`), and `show` (*no longer accepted here*). `archive import` never brings a claim back: a claim the log does not know is pending, and a claim taken back stays so. `--format json` is `sync-unaccept-v1` ([JSON output](../json.md#sync-unaccept-v1)); a refusal is `refusal-v1`. **A repository below format 12** refuses it, naming `prikk format upgrade --to 12`.

## `received`

**`uncommit`, `received remove`, `sync accept` and (0.72.0) `sync unaccept` say that the content stays** in this repository's store and that no command removes it; an archive imported into a new repository is the way to a store without it ([backup and restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit); for an object over 256 MiB, which `archive export` refuses, the way is `bundle export --ref <branch>` and then `bundle import --adopt` in a new repository). If a commit held a password, change the password.

**Removing a received pointer: `received remove`.** `received remove <remotes/…> [--plan-only]`
removes one received ref's own pointer from the received-index container — the same container
`bundle import`/`archive import` write and `cat`/`tree`/`extract` read at a bare
`remotes/…` point (`checkout` refuses one, in every mode). **The objects it reached are not removed, only the pointer**: a stored `Block`,
`RefState`, `Patch` or `Blob` nothing else reaches any more is reported by `prikk verify` as an
**unreached object** (`unreached_objects`, with `object_type` one of `"block"`, `"ref-state"`,
`"patch"`, `"blob"` or `"tag"`) and by `prikk doctor` — never a failure (the fields are in [JSON output](../json.md#verify-report-v1)). **A
`Patch`, a `Blob` or a `Tag` that nothing reaches is one count line, not a warning each** (content left behind, for example, by a commit taken back with
`prikk uncommit`, a received ref removed, a rolled-back block, discarded commits, or an import that was refused or interrupted
after its objects were written: nothing was published under it, so there is no trust question): `verify` prints `unreached content: N object(s) (P patch(es), B blob(s)) that nothing reaches -- …` (with `, T tag(s)` after the blobs where a tag is unreached) (no line at all when
there are none), `doctor` gives one `info` issue, `PRIKK-DOCTOR-UNREACHED-CONTENT`, and `verify --format json` is unchanged:
`unreached_objects` still lists **every** object with its `object_type`, so the detail moved to where a tool reads it. The `unreached
objects: N` line stays the total. A `Block` or a `RefState` keeps its per-object warning (`PRIKK-DOCTOR-UNREACHED-OBJECT` for
`doctor`), because its publication trust was not checked. Exit codes are unchanged. A rolled-back or
`received remove`d block's own patch (and the blobs its own operations name), a claimless accepted
patch, and a crashed or interrupted import's leftover patch and blob objects are counted too. An
object counts when no tip, no WAL record and no pending patch (with the blobs its operations name)
reaches it. A `Block`/`RefState`'s own publication trust is skipped while it stays
unreached (reclassified, and checked again, the moment something reaches it); a `Patch`/`Blob` has
no publication-trust concept to skip in the first place — for them this is purely a presence
record. The bytes stay either way; no command removes them (no reclamation exists, and none is scheduled). **A Block this version cannot read** (a path in its history is
outside what this version of `prikk` accepts, as an older prikk let an archive land) **and that nothing reaches is a warning too**: `verify` prints `warning: block <id>: state root not verified: …` and exits `0`, and `doctor` gives
`PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE`, so `received remove` of the ref that reached it is the way out.
While something reaches such a block it still fails `verify`; genuine damage (a state root that does not verify) in an unreached
block still fails. `archive export` of such a repository carries the block's patch, and `archive verify` and `archive import` accept
it as unreached (see "One case is held, not refused", above). When `verify` also reports a
damaged object, the walk cannot read past it: objects reached only through the damaged one are
counted as unreached, and their publication trust is not checked, so the count can include objects
that are in fact reached. `verify` still fails on the damage itself (`verify/reachability.rs`,
`verify/objects.rs`). `--plan-only`
reports what would be removed — the pointer's own current target — writing nothing (a name with no received pointer is
refused, with or without `--plan-only`: `no received pointer named remotes/heads/x -- nothing to remove`, exit `1`), but it still takes the container's lock for the duration of the read: the same
reason `compact`'s own `--plan-only` variants do — an operator acts on what a preview reports, and
the read should not go stale against a concurrent writer before it reaches the terminal; the lock
is released once the read is done. A real run saves the removal to the recovery log
unconditionally, naming the run id so `prikk doctor --recovery-restore <id>` can undo it, as long
as nothing has since written to the same slot (a later, sound re-import of the identical name makes
the restore refuse, rather than silently discarding it). Refuses a name that does not start with
`remotes/`, a name with no received pointer, and a damaged received index, the same way `compact
--received-index` already does.

## Size bounds on incoming artifacts

RFC 158 Stage A: `bundle import`, `bundle preview`, `bundle
verify`, `sync compare`, `sync build` and `sync accept` all read a file arriving from outside the
repository, and every one of them refuses **before reading it** when its size is over the bound —
on the open file's own metadata, so nothing large is allocated to discover it is large, then
enforced again while it streams, so a lying declared size is still caught. Every refusal names what
was too large and its size, the bound applied (in bytes and the nearest binary unit), where that
bound came from, and how to change it; none of them says "malformed" or a bundle is "persisted"
data, since neither is true of an oversized but otherwise well-formed input.

Each size bound and each count bound below is set by the variable named beside it, except the have-list's, which are fixed. The size bounds:

| bound | default | applies to | override |
|---|---|---|---|
| bundle | 256 MiB | `bundle import`/`preview`/`verify` | `PRIKK_BUNDLE_MAX_BYTES` |
| sync exchange artifact | 256 MiB | `sync accept` | `PRIKK_EXCHANGE_MAX_BYTES` |
| sync summary | 16 MiB | `sync compare` | `PRIKK_SYNC_SUMMARY_MAX_BYTES` |
| have-list | 64 MiB | `sync build --have` | fixed — no override exists |

A bundle and a sync exchange artifact also each declare a count of objects they carry (bundles) or
of patches/blobs/author keys/claims (exchange artifacts), bounded by `PRIKK_BUNDLE_MAX_OBJECTS` and
`PRIKK_EXCHANGE_MAX_OBJECTS` respectively (default 100,000 each), and the sync summary's ref count
by `PRIKK_SYNC_SUMMARY_MAX_REFS` (default 100,000). The have-list also has a fixed count bound, 100,000 patches, with no override.

**The per-object bound** applies to `bundle import`, `bundle preview`, `bundle verify` and `sync
accept` — everything that decodes objects from outside, never to a repository's own `commit`, which
is not bounded by default. It measures an object's *encoded* size as it travels — its content plus
a header — checked on the length prefix before the object's bytes are copied or decoded. **So a
file of exactly the bound you set refuses:** the header adds **69 bytes** (measured, for text and
binary files alike, and pinned by a test), so a file of N bytes needs a bound of at least N + 69.
The refusal names the size it saw, which is that N + 69. Default: 256 MiB, the same as the total
bundle/exchange bound, so it is inert at the defaults — it only acts once an operator lowers it.
Resolved highest-precedence first: `--max-object-bytes N` on the command itself (on `bundle import`,
`bundle preview`, `bundle verify`, and `sync accept`), else the repository's own
`incoming.max-object-bytes` in `prikk config` (not available to `bundle verify`, which opens no
repository), else the default. The bound is never taken from the input it bounds — nothing inside a
bundle or exchange artifact can raise it, and nothing an import or accept writes can reach
`.prikk/config`.

**All three bundle-reading commands stream a regular file** rather than buffering it whole
before the store sees a byte, but by different amounts, because each needs a different amount held
in memory while it works:

- **`bundle import`** stays an open file the store reads and re-reads in place, deciding and
  writing one object at a time; its own memory follows roughly the size of the largest single
  object the bundle carries, not the whole bundle (measured, one 100 MiB object: about three times
  the object's own size, 3.06).
- **`bundle verify`** decodes one object at a time and keeps nothing past its own turn, the same
  shape as `bundle import` — its own memory also follows roughly the largest single object, a
  little lower than `import`'s own figure since it never writes (measured, one 16 MiB object:
  about 2.3 times the object's own size).
- **`bundle preview`** reads an object by seeking to its own range too, and never keeps a decoded
  `Blob` past the one call that read it (a `Blob` is file content, not closure metadata, so
  holding every one read would rebuild the whole bundle in memory one blob at a time). What is
  left is the comparison's own real working set: for one object, that is the object itself
  (measured, one 16 MiB object: close to `import`/`verify`'s own figure on the identical bundle);
  for a bundle that creates many files at once, the comparison genuinely holds each file's own
  content once while it decides what changed, so its own peak still grows with how much a bundle
  changes, not with the bundle's own size on disk (a mixed 158 MiB bundle peaks around 162 MiB,
  where `import`/`verify` on the
  identical bundle peak under 15 MiB).

A pipe or FIFO input to any of the three is unchanged: a non-seekable input cannot be read twice,
so it is still read into memory whole before anything else happens.

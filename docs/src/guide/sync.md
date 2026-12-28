# Sync

`prikk sync` negotiates between two repositories through files, with no network code in prikk itself
(RFC 116). The same artifact carries tags, adopted separately from sealing (RFC 117). See [Security and Signing Setup](security-setup.md) for the maintainer key both sides need
before sealing or adopting anything sync brings in.

```sh
prikk sync summary   --output <file>
prikk sync compare   --summary <file>
prikk sync have      <ref> --output <file>
prikk sync build     <ref> --have <file> --output <file> [--force]
prikk sync accept    <file> [--claims-out <file>] [--force] [--format json]
prikk sync pending [--format json]
prikk sync seal      <ref> --claim <id>
prikk sync seal      <ref> --claims <file>
prikk sync tags
prikk sync adopt-tag <name>
```

**One person on two machines** (a key per machine, adopting the second machine's key, checking an author out of band, and a lost machine) is its own guide: [Working on More Than One Machine](more-than-one-machine.md).

**Taking another person's work into your own repository** (an author proposes, you review and seal it under your key) is its own guide, with every command run: [An Author Proposes, the Receiving Maintainer Seals](propose-work.md). **Never open someone else's repository with a command that reads your maintainer seed.**

## The loop, as a person actually runs it

Two repositories, A (has content B wants) and B (wants it), moving files by whatever means the two
operators already have — email, a shared drive, a USB stick. Every step below names the file the
previous step produced.

```
A: prikk sync summary --output summary.bin
B: prikk sync compare --summary summary.bin
B: prikk sync have <ref> --output have.bin
A: prikk sync build <ref> --have have.bin --output artifact.bin
B: prikk sync accept artifact.bin --claims-out claims.txt
B: prikk sync pending                              # optional, observational
B: prikk sync seal <ref> --claims claims.txt
B: prikk sync tags                                 # optional, observational
B: prikk sync adopt-tag <name>                      # per tag, if any arrived
```

**`summary`** publishes every `heads/*` ref A holds, each with its own patch-set digest and count —
a few hundred bytes regardless of history size. **`compare`** reads a summary against B's own refs
and reports each as `in-sync`, `differs`, `remote-only` (B lacks it), or `local-only` (A lacks it).
**`have`** is B's own reachable patch-id list for one ref B wants — the input `build` needs to
compute exactly what B is missing. **`build`** is A's side of that computation: it writes an
artifact carrying the delta, one recognition claim per block the delta touches, and every local tag
whose target lies within the ref's ancestry. **`accept`** verifies and stores everything the
artifact carries — patches, blobs, claims, tags — and reports what it found; it does not seal or
adopt anything by itself. **`pending`** lists patches accept has stored that are not yet reachable
from any of B's own blocks. **`seal`** takes the claim ids `accept` wrote out and turns the accepted
patches into B's own sealed blocks, under B's own maintainer key. **`tags`** lists every tag B has
received (one B has adopted stays listed), with its current signature outcome and whether B's own history can resolve
it yet. **`adopt-tag`** creates B's own local tag for one received tag, once B holds the same patch
set locally.

## Carrying a second branch

`seal` puts the patches of a claim on the tip of the ref you name, so that ref has to hold the history
the claim was made on. To carry a branch that forks from one you already hold, create it first, then run
the loop for it:

```
B: prikk branch create heads/feature --from heads/main     # before the first sync have for it
B: prikk sync have heads/feature --output have.bin
A: prikk sync build heads/feature --have have.bin --output artifact.bin
B: prikk sync accept artifact.bin --claims-out claims.txt
B: prikk sync seal heads/feature --claims claims.txt
```

Without the `branch create`, a claim for `heads/feature` whose parent block `heads/feature` does not
reach is refused before anything is written (`error: precondition not met: sync seal heads/feature:
claim … builds on block …, which heads/feature does not reach …`), and the message names the
`branch create` to run. "Already fully sealed" is judged against the ref you name: a patch another ref
sealed is still work for this one. If the claims file carries the whole chain, root first, the ref is
built claim by claim and no `branch create` is needed.

**A `sync seal` that was stopped can be run again.** Each claim's seal is complete on its own, so a kill (a crash, a closed terminal)
leaves the claims already sealed sealed. If the ref is the current branch, the worktree is marked as interrupted until the batch has
written it (`prikk status` prints `interrupted materialization: …`), and the dead process leaves its active lock behind, so the next
command meets `lock conflict`: `prikk unlock --lock <the path it names> --yes` clears it when its holder is gone. Then run the same
`sync seal` again. It seals what is left, skips what is sealed (`already fully sealed -- no-op`) and writes the worktree. **If every
claim was already sealed and only the worktree was left behind, it still writes the worktree**, prints
`finishing the interrupted materialization of <ref>: …`, and clears the marker only after the files are written; a file of yours in the
way of one of them refuses with the path and `prikk branch switch <ref>`, and leaves everything as it was.

## Taking accepted work back

*(0.72.0, repository format 12: `prikk format upgrade --to 12`, which every prikk older than 0.72.0 then refuses to open.)* `prikk sync accept` stores work that you have not sealed; if you do not want it (a lost machine signed it, or it was a mistake), `prikk sync pending` lists it and `prikk sync unaccept <patch-id>...` takes it back. **It takes back exactly the patches you name, or nothing.** The ids must be all the patches of every claim that holds any of them, and of every pending claim that builds on those; if they are not it refuses, says which patch is missing and why, and prints the whole command, which works as printed:

```text
$ prikk sync unaccept 6d04ff5e…
error: refusing to take back only some of this work: taking back works on whole claims, and on the pending claims that build on them, and these patches are needed too:
  d252a7e3…: it is in a pending claim that builds on work you named (claim 70d32d0a…)
Nothing was taken back. The command that takes back all of it:
  prikk sync unaccept 6d04ff5e… d252a7e3…
$ prikk sync unaccept 6d04ff5e… d252a7e3…
taken back: 2 patch(es) in 2 claim(s)
…
what was taken back stays on this disk (`prikk verify` calls it unreached, as after `prikk uncommit`), and an archive made before this still holds it
the same work comes back when you accept an artifact that carries it (`prikk sync accept <artifact>`): the same one, or a later one from the same branch; keep the artifact if you may want it, and to keep the work away, do not accept from that branch, and look at `prikk sync pending` before you seal
```

- **Sealed work is not taken back** (`prikk rollback-draft` is the verb for a sealed patch), and an id that is no accepted patch here is refused, naming `prikk sync pending`. An id that was taken back before counts as named and changes nothing.
- **It removes nothing.** The patches, blobs and claims stay in the store, and an archive made earlier holds them. A store without them is an archive imported into a new repository: see [Backup and Restore](backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit).
- **Who learns of it:** `sync pending` stops listing the patches and says `taken back here: N patch(es) …`; `sync seal --claim` refuses the claim, naming accepting again; `archive export` leaves the claims, patches and blobs out and counts them; `show` says *no longer accepted here*; `verify` calls them unreached.
- **It comes back when you accept an artifact that carries it: the same one, or a later one from the same branch.** A later artifact of the same branch carries the earlier work it builds on (the sender cannot know you took it back), so an ordinary `prikk sync accept` of the next delivery from a sender whose work you took back puts that work in the pending list again; `sync accept` says `accepted again: N claim(s) …` (also when nothing in the artifact was new). **To keep it away, do not accept from that branch, and look at `prikk sync pending` before you seal.** `archive import` never brings a claim back.
- **If the log that remembers it is damaged** (`.prikk/unaccepted.container`), nothing reads it as *nothing was taken back*: [Troubleshooting](troubleshooting.md#sync-and-bundles) has the two ways out. An incomplete record at its end: `prikk doctor --repair-tails`. Damaged inside, or missing: `prikk doctor --unaccept-all --plan-only` lists what it would do, and `prikk doctor --unaccept-all` sets the damaged file aside and takes back **every** accepted claim whose patches no block holds: accepted work that you still wanted is no longer pending either, and you accept its artifact again to have it back.

## What it does — and does not do

**prikk does not move the bytes, and does not encrypt them.** A file `sync build` writes contains
repository content **in the clear**. prikk guarantees integrity and authenticity — every object is
content-addressed and every claim, tag, and sealed publication is signed — never secrecy. The channel
that moves the file is the operator's choice and the operator's responsibility. What travels is
narrower than "everything," though: the artifact carries only the objects the delta and the ancestry
walk actually name, plus **public** key material for the patches' own authors — never a secret key or
seed, which live only in each operator's own key directory and never appear in any artifact.

**A deletion's own content travels too.** An artifact carries the content each deleted node held, so the
receiver can replay and roll back that deletion. When nothing stored it — a text file whose edits only
ever travelled as spans — `sync build` derives it by replaying the history and carries the result,
checked against the id the deletion names.

**prikk stays off the network by design, not by omission.** Every check in the accept path already
treats the artifact as untrusted input from an unknown origin; adding a transport would add attack
surface without adding verification strength, so RFC 116 ruled network code out of scope.

**What `sync` does, the receiver does under its own key, always.** Accepting an artifact never adopts a
maintainer key, never advances a ref, and never creates a local tag by itself — those are separate,
explicit acts (`seal`, `adopt-tag`), each signed locally. **Two other commands, which are not `sync`, publish the sender's own signed records instead:**
`prikk archive import --adopt` (for a branch the repository lacks; since 0.68.0 it republishes the archive's ref-log records) and, since 0.70.0,
`prikk bundle import --adopt` of a bundle made with `--with-ref-log` (for a branch the repository lacks or holds). Neither adopts a key, and neither moves a branch unless you
ask for `--adopt`. They are described in [Following One Branch From a Shared Place](shared-branch.md).

**An object's id is the hash of its payload, and signatures are not part of the payload.** So a receiver
that seals the same patches, in the same grouping, onto the same parent produces the sender's block id
and the sender's `RefState` id exactly; only the signatures on them differ. (Measured: a receiver
sealing one accepted claim under its own maintainer key got the sender's block and `heads/main`
`RefState` ids.) Sealing the patches in a different grouping, or onto a different tip, gives different
ids. A sender's tag and the receiver's adopted tag are different objects: `adopt-tag` writes a tag object
and `RefState` of its own, naming the same target block.

**An `accept` interrupted partway never leaves a dangling reference.** `accept` takes its lock before it
validates anything (so a second writer waits, and then meets a lock conflict if the wait runs out, while it validates, not only while it writes)
and holds it continuously through the last write, which it makes in a fixed order: patches and blobs first
(content-addressed and idempotent, so a replayed `accept` writes nothing new for anything already
present), then AUTHOR key material, then claims and tags last. Claims and tags are what every other
command treats as "this was accepted," so if `accept` is interrupted partway through, part of the
artifact may already be sitting in the object store, but nothing yet points at it as accepted — there
is no reference naming content that was never stored. Running the exact same `accept` again simply
continues it to completion: the content already written is skipped, not rewritten.

**How much memory `accept` uses.** `accept` reads the artifact file twice, one object at a time, and never
holds it whole: the first pass validates every object (nothing is written), the second writes each one after
checking it is the object the first pass validated (an artifact file changed between the passes is refused
before the changed object is written). So its memory follows the **largest object** the artifact carries,
not the artifact, **plus about 650 bytes of memory for every object it carries** (measured: 13 MB of heap for
the 20,052 objects of a 10,000-patch artifact). An artifact of many small objects therefore needs a few
megabytes however large it is, and one file of N bytes costs about three times N while it is stored (measured, one 100 MiB
object: 3.06 times), the store's own write path, as with `bundle import`.
A named pipe cannot be read twice, so it is read once into memory (up to `PRIKK_EXCHANGE_MAX_BYTES`).

**One id, several signers, in format 7 and later.** After the receiver has sealed the sender's patches as above,
importing the sender's bundle of that ref merges: each shared object keeps one stored copy carrying both
maintainers' signatures, and the import reports `objects gaining signatures: N`. The same happens in the
other order, when the receiver imports first and seals afterwards. What may join a stored object is
checked first: every incoming signature must verify, or the whole import or exchange is refused with
nothing written; a MAINTAINER signature is kept only if this repository has adopted its key, and is
otherwise dropped and named on a `signature not stored:` line; an AUTHOR signature needs key material
under the usual trust-on-first-use rules. Nothing arrives pre-trusted.

**An object carries at most 4 counted signatures when an import or exchange would store it.** Every
signature counts except a MAINTAINER signature by an adopted key that verifies; above the limit the whole
import or exchange refuses, naming the object, `at least 5 counted signatures` and `limit of 4`, and writes
nothing — counting stops there, so the number is not the object's total. It applies
to new objects and merges alike, and to the `RefUpdate`s of the ref log that `archive import --adopt` republishes (0.68.0). Local commands never check it and are never refused. `seal` signs with
an adopted maintainer key, which does not count; your own AUTHOR signatures do, so on an object whose set
they helped fill, another signer's copy is refused. See
[Trust and Threat Model](../reference/trust-threat-model.md). A format-6 repository (one an older
release made and nobody upgraded) holds one signed copy per id and refuses with `existing container
record for <id> differs from candidate`, naming `prikk format upgrade`.

**Divergence is reported, not treated as damage.** If an accepted patch does not apply to the
receiver's current tip, that means the two histories have moved differently since they last agreed —
ordinary, not corruption. **Two machines that both worked on one branch and took each other's work with `sync seal` are in a state `sync seal` cannot continue from:** the files are equal and the tips are not, so every later `sync seal` between them refuses. [Working on More Than One Machine](more-than-one-machine.md#6-when-both-machines-worked-at-the-same-time) says what to do instead, including how to give the two machines one tip again.

## Limits

- **No remote-tracking, no named remotes, no discovery.** Every step names a file explicitly; prikk
  remembers nothing about who you last synced with. Each round starts from nothing.
- **Each exchange costs O(history), not O(change).** A have-list is 32 bytes per patch reachable from
  the ref — at 100,000 patches, roughly 3&nbsp;MB, sent on every exchange regardless of how small the
  actual delta turns out to be.
- **Adopting a tag resolves by scanning local blocks**, so its cost follows the length of the branch.
  Measured on the 0.69.0 release build, one long branch of one-patch blocks, the whole `sync adopt-tag`
  command, three runs each: about 7&nbsp;ms over 500 blocks and 30&nbsp;ms over 2000 (4.3 times the time
  for 4 times the blocks). 0.23.0 measured 12.6 and 86 ms and called it superlinear; it no
  longer is, on this shape.
- **The summary covers `heads/*` only.** `remotes/*` never appears in it — received, unsealed
  history is a separate namespace. **Tags are not listed in the summary, but they do travel in the
  build artifact and are adopted separately** (RFC 117) — a repository can receive and adopt tags
  even though `compare` never mentions them.
- **`sync compare`, `sync build` and `sync accept` each refuse an oversized input file before
  reading it**, and `sync accept` refuses any one object inside the artifact over a separate
  bound you can set (equal to the total by default, so it only bites once you lower it) — see
  [Size bounds on incoming artifacts](../reference/commands.md#size-bounds-on-incoming-artifacts)
  for the defaults, the refusal wording, and how to raise or lower either one.

## Out of scope

Transport, remote-tracking, and tag deletion are not built. Nothing here documents them as
forthcoming.

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| `sync` has nine subcommands — `summary`, `compare`, `have`, `build`, `accept`, `pending`, `seal`, `tags`, `adopt-tag` — each reading and writing local files only. | [`sync.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/sync.rs) |
| `summary` lists every `heads/*` ref with its patch-set digest and count; `remotes/*` never appears, and `tags/*` is filtered out deliberately. | [`summary.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/sync_negotiation/summary.rs) |
| `compare` reports each ref as `in-sync`, `differs`, `remote-only`, or `local-only`. | [`summary.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/sync_negotiation/summary.rs) |
| A have-list carries 32 bytes (one `ObjectId`) per patch reachable from the ref. | [`have_list.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/sync_negotiation/have_list.rs) |
| `build` computes the delta against a received have-list, signs one recognition claim per block the delta touches, and includes every local tag whose target block lies within the synced ref's ancestry — even when the patch delta itself is empty. | [`sender.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/sync_negotiation/sender.rs) |
| `build` prints a confidentiality notice — the artifact contains repository content in the clear and prikk does not encrypt it — whenever it writes one. | [`sync.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/sync.rs) |
| The exchange artifact (`PEXCH002`) carries patches, blobs, public AUTHOR key material, recognition claims, and Tag objects; author key material is `{key_id, public_key}` only, never a secret key or seed. | [`artifact.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_exchange/artifact.rs), [`author_key_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_key_index.rs) |
| `accept` verifies and stores everything the artifact carries and reports signature outcomes; it adopts no key, advances no ref, and creates no local tag by itself. | [`accept.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_exchange/accept.rs) |
| `pending` lists accepted patches not yet reachable from any local block. | [`patch_exchange.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_exchange.rs) |
| `seal` turns accepted patches named by claim ids into sealed blocks under the receiver's own maintainer key, ordered by each claim's own signed parent relationships; it refuses a target ref whose history this repository does not trust; it judges "already sealed" against the target ref's own history and refuses, before writing, a claim whose parent block that ref's tip does not reach. | [`seal_from_accepted.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/seal_from_accepted.rs), [`recognition_claim.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/recognition_claim.rs) |
| `tags` lists every received tag (adopted or not) with a live signature outcome and current resolution state (`Resolved`, `NotHeld`, or ambiguous); `adopt-tag` resolves one by patch set and creates a **local** tag under the receiver's own key, refusing when the patch set is not yet held or resolves ambiguously. | [`tag_travel.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/tag_travel.rs) |
| Tag resolution by patch set is a full local-block scan (measured on 0.69.0: ~7 ms at 500 blocks, ~30 ms at 2000, one long branch). | [`patch_set_digest.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_set_digest.rs), [RFC 117](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/117-tag-sync.md) |
| Negotiation is by artifacts; prikk stays off the network and `prikk-store` stays bytes-in/bytes-out by design. | [RFC 116](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/116-sync-negotiation-and-transport.md) |
| A received Tag object is stored and reportable; sync never mints a local tag — adoption is a separate, explicit, receiver-signed act. | [RFC 117](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/117-tag-sync.md), [`tag_travel.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/tag_travel.rs) |
| Transport, remote-tracking, and tag deletion are not implemented. | [`sync.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/sync.rs), [RFC 116](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/116-sync-negotiation-and-transport.md) |

## Provenance

This guide covers RFC 116 (stages 1 through 7) and RFC 117 stage 3. It is documentation-only and
does not change CLI behavior, artifact format, signing, trust, or repository state.

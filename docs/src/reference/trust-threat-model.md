# Trust and Threat Model

This page is the reference for Prikk's trust and threat model. It describes prikk 0.72.0 and is
grounded in the code and the records listed in the anchor table at the foot of the page.

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- `.prikk/` is Prikk's native repository format and is not Git-compatible storage.
- Ref pointers are mutable, not roots of trust.
- Maintainer trust is repository-local with the current minimal `required = 1` policy.
  The local account that can write `.prikk` controls that repository's trust: it can `trust maintainer
  add` a key of its own, with no signature from an adopted maintainer, and seal under it.
- `verify` is not a global trust proof.
- A MAINTAINER key can be removed, retired from a recorded point, or rotated. There is no hardware signing, remote trust, distinct
  peer or sync trust framework, or a stable migration policy for the repository format or the trust policy. An author key can be retired in one repository of format 12. No other repository learns of it, and an archive does not carry it. prikk has no revocation that reaches other repositories, no rotation and no expiry for author keys ([Retiring an AUTHOR Key](#retiring-an-author-key-and-work-taken-back-format-12)). (Moving to a second machine, and losing one, are in [Working on More Than One Machine](../guide/more-than-one-machine.md).) Sync and tag adoption make no new trust decision of their own — every
  trust check either resolves against locally-held history or the receiver's own already-adopted keys;
  see [Trust Roots and Roles](#trust-roots-and-roles) below for the tag-adoption specifics.
  For AUTHOR keys specifically (DC-53 Stage 2): one `key_id` is permanently bound to the first public
  key ever recorded for it in a given repository; attempting to sign under the same `key_id` with a
  different key — whether from a genuine rotation attempt or an impersonation attempt — is refused
  identically, and is indistinguishable as the reason for the refusal.
- Durability and recovery claims are supported by current unit and integration tests, not by a
  completed crash-matrix or fuzzing campaign.
- Repository *mutation* is exercised by project gates on Linux, macOS, and Windows (DC-87 Stage 2).
  Windows' anchoring guarantee is weaker than Linux/macOS in one stated way — see
  [platform support](./platform-support.md) for the exact gap and which of the eight live durability
  guarantees (G1–G4 and G6–G9 in `crates/prikk-store/src/foundation/fsutil/contract.rs`) are held, weaker, or documented no-ops there. Read-only commands are CI-gated on macOS
  and Windows too — see [platform support](./platform-support.md).

Changes that alter trust, threat, verification, signature, key-management, durability,
platform-support, or production-readiness claims require architect review or accepted RFC/DC coverage.
The local persistence and crash-recovery boundary is covered by the
[durability and crash recovery](./durability-recovery.md) reference. The current `verify` / `doctor`
diagnostic catalog is covered by the
[integrity and recovery diagnostics](./integrity-recovery.md) reference. How to set up the seed files and
the repository-local maintainer trust is covered by the
[security and signing setup](../guide/security-setup.md) guide. Physical trust-store paths and other
`.prikk/` authority boundaries are covered by the
[repository layout and authority](./repository-layout.md) reference. Repository path validation and
worktree write-safety limits are covered by the
[path and worktree safety](./path-safety.md) reference.

## Trust Roots and Roles

Current signing uses role-bound Ed25519 signatures. The signature preimage binds the algorithm, object
type, object id, signer role, and key id. Signer roles include AUTHOR and MAINTAINER. Ed25519 signing
and strict verification live in `prikk-crypto`; trust stores, key persistence, rotation, revocation,
and policy are outside that crate.

AUTHOR signatures identify the key used by the authoring path for Patch envelopes. Production commit
and rollback-draft authoring use real Ed25519 AUTHOR signatures. **Prikk maintains a repository-local
AUTHOR key-material store and `verify` checks every reachable Patch's AUTHOR
signature against it.** Prikk implements **no** AUTHOR rotation, expiration, or
identity policy; **a repository of format 12 can retire an AUTHOR key for itself** ([below](#retiring-an-author-key-and-work-taken-back-format-12)).

**What AUTHOR key material proves, stated precisely (DC-53 Stage 2).** A repository records each
`key_id`'s public key the first time it observes a Patch signed under that name — trust-on-first-use,
and that first observation is **not** itself verified against anything. Every subsequent appearance of
the same `key_id` is checked against the key recorded at first contact, and one `key_id` is permanently
bound to one public key for the life of that repository. **What this proves is "the same `key_id` has
always signed under this name here" — not "this author's claimed identity is genuine."** A reader must
be able to tell *"prikk verified this author"* apart from *"prikk verified this author is the same one
as last time"*, because only the second is true. **Since 0.70.0 the recorded public key is shown** (`prikk trust author list`, and `public_key` beside the key id in `show`, `status --format json`, `sync pending` and `sync accept`), so that the first sighting can be checked out of band: compare it with `prikk key public --role author` on the author's machine, over a channel you trust. Showing it adds no authority: what *sound* proves is as stated above.

When AUTHOR key material travels in a bundle (`prikk bundle export`/`import`, DC-53 Stage 2), the same
limit applies with one further step: a transported key is supplied by the sender. A signature that
verifies against a key which arrived in the same bundle proves only that the two are internally
consistent — an attacker who re-signs a Patch with their own key and ships that key in the bundle
produces a bundle that verifies perfectly. Import records transported material under the same
first-contact rule as local material; it performs no additional check of who actually holds the key.
Transport does not weaken the maintainer signature's own role in DC-78's exchange claim — a receiver
still relies on that signature for the decision to include imported patches at all; AUTHOR verification
adds continuity of authorship on top of it, and does not replace it.

MAINTAINER signatures identify publication objects. `seal` uses real role-bound Ed25519 MAINTAINER
signatures for Block, RefState, and RefUpdate envelopes and verifies the signer against the local
maintainer trust policy before publishing. The same gate — the local operator's own signer checked
against the local trust policy before any object or ref write — applies to every operation below (for
`prikk ref complete` it gates the *completing* signer, separate from the check of the original signer
the interrupted publication's own leading `RefState` already carries):

<!-- rfc118-stage3-gated-operations:start -->
`seal`, `merge`, `sync build`, `sync seal`, `sync adopt-tag`, `prikk tag create`,
`prikk branch create`, `prikk branch close`, `prikk branch reopen`, `prikk ref complete`, `prikk bundle import --adopt`.
<!-- rfc118-stage3-gated-operations:end -->

This list is derived, not transcribed: it names every `GatedOperation` variant `verify_signer_trusted`
accepts (`crates/prikk-store/src/trust.rs`), and a test binds it bidirectionally against this page
(RFC 118 stage 3) so it cannot silently drift. **That binding proves only that this page and the enum
agree on which operations gate — not that every operation which *ought* to gate does.** No
enumeration of gated operations can catch an operation that is absent from it. That is a standing,
unenumerable risk this list cannot close, and it is stated here rather than implied away by the list's
own precision.

**Tag adoption is the receiver's own signed act (RFC 117 T4), never conjured from someone else's
assertion.** `sync build`/`accept` can move a Tag object into the received namespace, but arrival is
not adoption: **trust does not expand on receipt.** A received tag's own MAINTAINER signature is
checked and its outcome (`Sound` against an adopted key, or `Unverifiable` against one this repository
has not adopted) is reported by `sync tags` — but that outcome never gates anything. An `Unverifiable`
tag is stored and reported exactly like a `Sound` one. Nothing advances until an operator explicitly
runs `sync adopt-tag <name>`.

`sync adopt-tag` creates a **new, local** `Tag` object, signed under the receiver's own maintainer key —
not a copy of the sender's. The sender's tag and the receiver's tag are different objects sharing the
same global identity: a locally re-signed tag carries a different `author_key_id`, and therefore a
different signature and a different object id, even though both name the identical patch set (a tag
names a patch set, not a block, which is why a received tag's target has to be *resolved* against the
receiver's own local blocks rather than pointed to directly — blocks diverge across repositories, patch
sets do not). Adoption requires the receiver's own signer to be locally trusted — the same
trust-on-first-use maintainer policy described above, checked the same way `seal` checks it. **Adoption
does not verify who the sender is.** It does not check the received tag's own signature outcome at
all: whether the sender's tag was `Sound` or `Unverifiable` has no bearing on whether adoption succeeds,
because adoption asserts what the *receiver* now holds and signs under its own key, not anything about
who sent it.

**Adoption refuses rather than guesses.** It refuses if no received tag carries the requested name, if
more than one received tag claims that name, if the named patch set is not held locally yet (not enough
of this repository's history has been synced), or if the patch set resolves to more than one local
block. Each refusal is a person's decision not to act on an unresolved question — not a cryptographic
guarantee that the correct answer was found.

**Repositories are anonymous. Identity lives in signer keys and in patch ids — never in a
repository.** This is a settled property of the shipped design, not an open question or a deferred
non-goal: prikk has no peers, only artifacts. `crates/prikk-cli/src/sync.rs`
opens with *"No network. No socket. No new dependency"* — every sync subcommand reads and writes
files, and there is no session, no remote party, and nothing to authenticate as a repository in the
first place. Checkable, not merely asserted:

- `RecognitionClaimPayload` carries `block_id`, `patch_ids`, and `parent_block_ids` — content ids
  only, never an originator field.
- `SyncSummaryRefEntry` carries `ref_name`, `digest`, and `patch_count` — again, no originator field.
- Tags travel and are adopted under the receiver's own key, above, not the sender's.
- All trust is local (`trust maintainer add`), gated through `GatedOperation`.

**An artifact asserts nothing binding.** A claim never gates admission and never confers trust: the
receiver applies the claimed order and either it produces a valid state — which the receiver then
seals under their own key, `verify_signer_trusted` unchanged and still gating — or it does not. A
hostile or simply wrong claimed order cannot forge a state. So "what is a remote permitted to
assert?" has an answer: nothing that binds the receiver. The receiver is the sole authority over its
own store.

**What this forecloses.** There is no repository identifier to spoof, no peer to impersonate, and no
origin field a receiver could be fooled by, because none of the three exists. That is a security
property this design has, not a gap in it — the "global identity trust" and "remote trust" entries
under Threat Boundaries below describe capabilities prikk does not have, not this: there is no
repository identity to add trust *around*, because the design never creates one.

## Key Input and Local Trust Store

Current key input is intentionally minimal. The CLI reads AUTHOR key material from
a seed **file** (`PRIKK_AUTHOR_SEED_FILE`, else the key directory's `author.seed`) and a key id
(`PRIKK_AUTHOR_KEY_ID`, else the key-id file beside the seed, else the legacy `author`), and MAINTAINER
key material the same way.

**A key id is a name, not an identity.** `trust maintainer add` refuses the two ways a name misleads: an id of the derived shape that is not the key's own, and a public key that can verify nothing; every other label is accepted, and a binding adopted earlier keeps verifying and is marked in `trust maintainer list`. A new key's default id is `ed25519-` and the first 16 hex
characters of its public key, so two installations do not collide by default. Nothing makes an id
unforgeable: anyone can sign under any id. What enforces identity is binding: a repository binds one key
id to one public key (trust-on-first-use for AUTHOR material, explicit adoption for MAINTAINER keys), and
refuses a different key under a bound id. A seed with no key-id file signs under the shared legacy id
`author` or `maintainer` ([what older releases left](release-compatibility.md#what-older-releases-left)), so two
such installations collide under that binding. The refusals say so, and name the route: new history signed
under a distinct id. A seed never travels through the
environment. The seed values are caller-provided 32-byte
Ed25519 secret seeds encoded as 64 hex characters. **Prikk does not provide local secret storage**,
but it does provide key generation and public-key derivation: `prikk key generate` draws a fresh
seed from the OS CSPRNG, `prikk key public [--seed-file <path>]` derives a public key from a seed
already held, and `prikk setup` composes both with `init` and `trust maintainer add` into one
command (RFC 135) — see [First Run](../guide/first-run.md). For the current setup workflow and
seed-handling warnings, see the [security and signing setup](../guide/security-setup.md) guide.

The local maintainer trust store supports a set of repository-local adopted MAINTAINER keys, with
`required = 1` continuing to mean any one adopted key's signature suffices. `prikk trust maintainer add`
adds a new key id to the set, or idempotently confirms an already-adopted id's matching key; it refuses
to replace an adopted id's key with a different one. This refusal is a trust-on-first-use rule: the
first public key seen for a key id is the one trusted for that id. `prikk trust maintainer remove`
takes an id out of the adopted set but not out of the record of which key it belongs to: a removed id
stays bound to its first key, adding it with a different key is refused (naming the id as removed
rather than adopted), and adding it with its original key works. Only an operator's own `add` and
`remove` change the adopted set, and a different key needs a distinct id. There is no remote trust
distribution.

`prikk trust maintainer list` and `prikk trust maintainer check --key-id <ID>` (RFC 138) read that
same set without changing it: `list` enumerates every currently adopted key and `check` answers
whether one specific id is adopted, both with `--format json` for a machine-readable answer. Both
answer *"whose signatures does this repository accept"* — **adopting a key moves no ref by itself; from then on this repository accepts what that key signs, its seals, branch changes and closures included. Adopting is the operator's own decision, and `trust maintainer add` writes its record unsigned by design.** `check` exits `0` when the key is
trusted and `1` when it is not (`not trusted: <id>`). `1` is also the exit for an unreadable policy,
since both mean "do not proceed"; `2` is for a missing or malformed `--key-id`. So `check && …` proceeds
only for a trusted key, and `--format json` tells "not trusted" (an answer object with `"trusted": false`) from
"cannot answer" (no answer object, an error on stderr).

## The Trust Chain (formats 9 to 12)

**Every change to a repository's adopted keys is a record appended to `.prikk/trust/transitions.container`** (RFC 172 §3A). A format-9 repository keeps the adopted set it had
when the chain began in the policy and key containers (the **root epoch**) and every later change in the chain; **the current set is the root epoch plus the chain, derived by one
function that every reader goes through** (by command, from the callers of that function, and measured by making it fail: `trust maintainer list`, `check`, `add`, `remove`, `retire`, `rotate`, `export` and `import`; `verify` and `doctor`; `log` and `show`; `seal`, `merge`, `branch create`, `branch close` and `tag create`; `bundle import` and `bundle preview`; `archive export`, `archive import` and `archive verify` (which answers, and says the carried keys were not checked); `sync build`, `sync accept`, `sync seal` and `sync tags`; and `key status`). Once a chain exists the policy snapshot is never rewritten, so a transition is one durable append and no second state can fall behind it.

- **A record** is `{ seq, previous_record_hash, action, signed_by, signature, statement }`. **The actions** are `Add { key_id, public_key }`, `Remove { key_id }`, `Retire { key_id,
  point, reason }` and `Rotate { from, to, public_key, point }`, and, in format 11, `MovePointEarlier { key_id, point }` (tag 5), and, in format 12, `RetireAuthor { key_id, public_key, point, reason }` (tag 6); the one-step verbs write all six (`add`, `remove`, `retire`, `rotate`, `retire --at` of a key that is retired already, and `trust author retire`). `signed_by`, `signature` and `statement` (`{ trust_tip, in_history }`) are absent in an
  unsigned record, **which is every record the one-step verbs write: they never sign and never read a seed.** A signed record is a portable
  authorization, so only an explicit command writes one: `trust apply` of a statement ([below](#statements-a-trust-change-signed-beforehand)). A signed record planted in the container is checked.
- **The trust tip** is the SHA-256 of the last record, or of the root epoch while there is no chain, so every repository has one (`trust maintainer list` prints it, and `trust-list-v1`
  carries it). **It is a deliberate name:** a ref's tip block is a different thing. **What is hashed** is on the page `trust_chain.rs` documents and a known-answer test pins: the record's
  body as stored, under the context `prikk.trust.transition.record.v1`; a signature covers the previous hash, the action, the signer and the statement (not `seq`, which the signer cannot
  know and the hash chain fixes).
- **`verify` says nothing about a whole chain, and an unsigned transition is never a warning** (nothing clears a past transition, so a warning would be unactionable). **Two blocking findings:**
  `PRIKK-TRUST-CHAIN-BROKEN` (a record that does not decode, does not link, or cannot apply: a wrong `seq`, a previous hash that is not the record before it or, for the first, the root epoch's,
  a different key under an id bound to another, a retire or rotate of a key that is not adopted at that point, an adoption of a retired key) and `PRIKK-TRUST-TRANSITION-INVALID` (a signature that does not verify against the key adopted at
  that point, or a statement for another trust tip). **A damaged chain fails closed: every reader and writer of the adopted set refuses, naming the sound-copy sequence**, and so do `commit` and `rollback-draft --append-inverse`, which queue work for a `seal` (start from a copy of `.prikk/`
  taken before the damage, run `verify` on it, re-apply the trust changes since). **Nothing repairs a chain automatically: that would change what is trusted.** A torn tail (an append killed
  inside) is different: writers refuse naming `prikk doctor --repair-tails`, which truncates exactly it, saving the bytes first.
- **A record kind or a format this prikk does not know is not damage, and it does not name the sound-copy sequence** (0.69.0). A chain record of a kind this prikk does not know (it knows 1 to 6), or a marker above the format it knows, is reported as ***this repository was written by a newer prikk (record kind N / format version N); upgrade prikk before restoring or changing anything*** (`PRIKK-TRUST-CHAIN-NEWER` in `verify` and `doctor`, way out `trust-chain-newer`, `manual`; exit `1`): restoring a copy would throw away sound work. **Format 11 (`prikk format upgrade --to 11`) admits one more record, tag 5, which moves a retired key's point earlier; in format 9 or 10 a tag-5 record is damage, as any record the format does not admit.** A retired key's point is the intersection of its recorded points, so a record can only take blocks out of what counts, never put one back.
- **The chain's witness: a chain file that is lost or cut while its witness survives is not silent.** Without a witness, deleting `trust/transitions.container`, or cutting it at a record boundary,
  would make the derivation fall back to the root epoch with `verify` and `doctor` silent, and a key the chain had retired, which the root epoch still holds, adopted again. **After each chain append, one record goes
  into a second append-only file, `.prikk/trust/witness.container`: the chain's new length and trust tip** (the same frames as the chain's, magic `PTRUWIT1`, 40 bytes of body; record `i` is for length `i`). **The derivation
  requires** the chain to reach the witness's length, its record at each length to hash to the tip the witness holds, and the chain to be **at most one record ahead** (a kill between the two appends). **Anything else is
  `PRIKK-TRUST-CHAIN-BROKEN`:** a chain file missing while the witness is not, a chain shorter than its witness, a record that is not the one recorded, a chain two or more ahead, a witness that is out of order or damaged. **It is what two reads in a row agree on:** a reader takes no lock, and a trust change landing between its read of the chain and its read of the witness shows the witness a record ahead for that one read ([concurrency and locking](./concurrency-locking.md#a-publication-in-flight)). Every reader
  and writer of the adopted set refuses, and the way out is the sound-copy sequence. **What reads no adopted set still answers:** `status`, `worktree-status`, `tree`, `cat`, `diff`, `extract`, `bundle export`, `bundle verify`, `branch switch`, `checkout` and the `sync` commands that only list or compare answer over a broken chain (measured with the anchor removed at format 10: `bundle export` and `extract` exit `0`; `archive export`, `log` and `trust maintainer list` refuse). **The crash rows:** killed between the chain's append and the witness's, the chain is one ahead, which is accepted, and **the next writer completes
  the witness before it appends** (so the gap is never two); killed inside the witness's append, it is a torn tail, which writers refuse naming `prikk doctor --repair-tails`, and which that truncates; the real-kill sweep covers both appends
  of every trust writer. `trust import` writes the witness after each chain record it writes (so the stage's own derivation checks it), and the trust-record file needs none of its own: its chain implies it.
  **The limits of the witness alone, stated plainly (format 9).** **(1) The chain file and its witness lost or cut together are silent:** both sit side by side in `trust/`, so a restore from an old backup, or a tool that
  skips files it does not know, loses them as a pair, and the set falls back to the root epoch (a key the chain had retired, which the root epoch still holds, is adopted again; `verify` and `doctor` exit 0). **Format 10 closes that
  for the cases below: see the anchor.** **(2) Someone who rewrites the chain and the witness consistently is the self-attesting case below, still undetectable** (format 10 included). A repository with one chain record and no witness (a kill
  between the first two appends) cannot be told from a witness that was lost, and is accepted at format 9.
- **The chain's anchor: a second witness, outside `trust/`** (RFC 172 §11; format 10). **After the chain's append and the witness's, one record goes into a third append-only file, `.prikk/anchor/trust.container`** (magic `PTRUANC1`,
  the witness's frames and the same 40 bytes of body), **so that what takes the chain and its witness together does not take it.** The derivation holds the chain to the anchor by the witness's own rule, and **an absent anchor (or an absent witness) at
  format 10 is `PRIKK-TRUST-CHAIN-BROKEN`, not a fallback to the root epoch:** `init` and `format upgrade` make both files, so a missing one was lost. A kill between the appends leaves the chain at most one record ahead, which is accepted, and the next
  writer completes the witness and then the anchor before it appends. **The anchor travels nowhere:** no archive, bundle or trust-record file carries it, and each repository's anchor follows its own chain. `verify` lists its torn tail as
  `trust anchor`, and `doctor --repair-tails` truncates it. **What it catches and what it does not** (the table is what a test holds, case by case, at both formats):

  | case | format 9, no anchor file | format 10, anchored |
  |---|---|---|
  | the chain and witness deleted | silent: the retired key is adopted again | **broken** |
  | both cut at a record boundary | silent | **broken** |
  | `trust/` restored from an older backup, the rest newer | silent | **broken** |
  | a tool that drops files it does not know (the anchor too) | silent | **broken**: an absent anchor is a refusal, not a fallback |
  | the chain alone lost or cut (the witness survives) | broken | broken |
  | **the anchor's last record lost** (an anchor emptied at a chain of one, or cut by one record) | n/a (there is no anchor) | **accepted:** it is the state a kill leaves between the witness's append and the anchor's. Nothing is adopted again, and the next trust change completes the anchor. An anchor two records behind, or emptied at a chain of two, is **broken** |
  | **all of `.prikk` restored to one older state** | silent | **silent:** a rollback of the whole repository, which no local file can see |
  | **someone rewriting the chain, witness and anchor consistently** | silent | **silent:** the self-attesting case below ("whoever can write `.prikk` writes the root epoch") |
  | a format-10 repository whose marker is lost, **`trust/` cut or older first** | n/a (there is no anchor) | **broken: `format upgrade` holds the anchor to the chain before it writes anything, and refuses** (the lost-marker restore and the 9 → 10 upgrade both; **at that step** the chain may be any number of records ahead of the anchor, never fewer, and the upgrade writes the anchor level with it; every other reader accepts one record, as the row above says) |
  | a format-10 repository whose marker is lost first, **`trust/` cut or older after the restore** | n/a (there is no anchor) | **broken: the restore writes 10 where the anchor is there**, so it is still read |
  | **the marker and the anchor lost together**, then `trust/` cut or older | n/a | **silent:** the restore writes 9, where no anchor is read, and says so (`limit:`), as a pair lost before the upgrade |
  | a pair lost before the repository was upgraded to 10 | silent | silent: nothing recorded it |
  | a format-10 repository's marker written back to 9, then `trust/` cut or older | n/a | **broken:** the anchor that is there is held at 9 too, by every reader and writer, as a prefix of the chain |

  **The limit of that row:** what is read as a torn tail can only be bytes that hold no complete record. A complete record that fails its checksum, or one whose body no record can have, is never a tail (`trust_chain/framed.rs`, RFC 164 Rule A), so an anchor made of junk reads as an incomplete tail, and `doctor --repair-tails` truncates it, only where the junk is not a record.

  **A format-9 repository that holds an anchor** (a stopped upgrade, or a marker written back) is held to it as a prefix: every record of the anchor must name the chain's record at that place. Nothing at 9 adds to the anchor, so a loss of what was appended after it is not caught; `verify` and `doctor` say the anchor is there and name `format upgrade`.
  It costs 90 bytes per chain append and one small file read per derivation.
- **The format marker rewritten by hand** (or `.prikk/FORMAT` alone restored from an older copy). The marker decides which of these files are read, so it is held to them.
  - **Written below what the repository holds:** a marker of 6, 7 or 8 over a chain, witness or anchor that holds anything is **a damaged marker, refused at open by every command**, because the policy snapshot those formats read would adopt again what the chain removed. `format upgrade` writes 10 where the anchor is there, after holding it to the chain, and 9 with its `limit:` line where it is not. An empty file is not a record: a stopped upgrade leaves one. Nothing here checks a number rewritten among 6, 7 and 8, and someone who also removes the chain, witness and anchor leaves nothing to hold the marker to (the self-attesting case below).
  - **Written above what the repository holds:** 9 over a format-8 repository reads as before (no chain is there, so the set is the snapshot's). 10 over a repository with no anchor is `PRIKK-TRUST-CHAIN-BROKEN` (an absent anchor at 10 is a refusal), and `format upgrade` does nothing there (`already 10`): the way out is the sound copy the sentence names.
- **What a chain checked from its own root does and does not prove.** The chain gives evidence and the relative checks below; it is not a lock. **A chain checked only from its own root is
  self-attesting:** whoever can write `.prikk` writes the root epoch, and an author can adopt a receiver's public key in the author's own repository, unsigned or signed by the author's own
  key. The chain closes nothing about that. What it adds is that every change is recorded, ordered and hash-linked, so a change that is not at the end of it, or that rewrites one before it, is
  found; and a later check against **what the checker already holds** (a trust tip a reader kept, a key it already trusts) can mean something.
- **Nothing is adopted from an artifact.** The chain never travels: `bundle export`, `archive export` and `sync` carry no transition, and `archive import`, `bundle import`, `bundle import --adopt`,
  `sync accept` and `sync seal` never adopt a key, a transition or a retirement from one. An archive from a repository with a chain carries, in its trust sections, the adopted set the chain derives, as
  the inert record it has always carried. Importing leaves the importer's adopted set and trust tip as they were (a test holds it). **A format-9, format-10, format-11 or format-12 repository's artifacts declare format 8.**
- **A repository of format 6, 7 or 8 has no chain:** `trust maintainer add` and `remove` write the policy snapshots. `prikk format upgrade` writes the chain's anchor, the witness if there is none, the
  marker and the replay-verified cache its `verify` writes, and nothing else; the chain begins with the first trust change after it. A repository made by `init` is of format 10, and its trust changes go to the chain.

## Retiring and Rotating a Key (formats 9 to 12)

`trust maintainer remove` keeps its meaning: **this key's signatures never count**, so everything it signed stops verifying (`verify` lists it; what only closed branches reach is listed as set aside instead of failing). **This is about the id**: what was signed under it. A public key adopted under two ids (a pair an earlier prikk allowed, 0.68.0: new ones are refused) keeps sealing as the other id, which `remove`, `retire` and `rotate --from` say, and `doctor` names when the id that ended is the one that was retired or removed (`PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED`). **A key that is retired is not removed:** `remove` of it is refused (exit `1`, nothing changes), because what it signed before its point still counts and `remove` does not change that; `remove` of a key that was removed or never adopted does nothing and exits `0`. Two verbs say something finer, each
**one unsigned record in the trust chain** that never reads a seed (RFC 172 §3C). **In a format-6, 7 or 8 repository both refuse, naming `prikk format upgrade`, and write nothing.**

- **`prikk trust maintainer retire --key-id K [--at REF=BLOCK ...] [--reason TEXT] [--plan-only]`** ends K's authority **from a point**. The point is a snapshot of ref tips: with no `--at`
  **every local ref's current tip** (heads and tags, each with its tip block and tip ref-state), so **at the default point nothing already in the repository stops verifying**; with `--at`,
  only the named refs, each at the latest ref-state whose target is the named block (a block that was never the tip of its ref is refused, naming `prikk log --ref`). `--reason` is recorded
  (1 to 1,024 bytes of UTF-8, no control character) and shown by `trust maintainer list`. A key that is not adopted (unknown, removed, or already retired) and the last adopted key are refused.
- **`prikk trust maintainer rotate --from K1 --to K2 --public-key HEX [--at REF=BLOCK ...]`** is one record: K1 is retired at the point and K2 adopted from it on. K2 passes the two checks
  `add` does (an id of the derived shape must be the key's own; the key must be able to verify). **A retired key is never adopted again**, by `add` or as a rotation's target; its id stays bound to its key, **and a public key is adopted under one key id, ever** (0.68.0): the key of a retired id is refused under any other id too (`maintainer-key-bound-to-another-id`), a removed id that holds it already included (a repository that holds one key under two ids), as is an adopted or a removed one, because under a second id a retirement would end the id and leave the key signing.
- **What counts: an object signed by the retired key counts if and only if the point reaches it.** A **block** that is an ancestor-or-equal of a recorded tip, **through every parent** (a merge's
  baseline names no parent and is not followed); a **ref-state or ref-update** in that ref's own log up to the recorded ref-state (a ref the point lists without a ref-state counts none); a **tag the
  point lists**. **Nothing after the point counts: a new block, a fork, a new tag, and a rollback record** (a ref-state after the point that moves a ref back to an old block is not counted,
  though the block it names is, being an ancestor of the recorded tip).
- **What `verify` says.** A signature by a retired key on an object the point does not reach is treated as a signature by a key not adopted *for that object*, and **only when no other signature on
  it counts**. For an object **a local ref reaches** (a branch or a tag; one that only closed branches reach is set aside instead, below) that is **`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`**, blocking, naming the key, the transition and point, and the object; its way
  out is `signed-after-retirement` (`manual`). For history **only `remotes/` reaches** it is the information RFC 172 D already gives an unadopted key (`received_unadopted[]`, exit 0), not widened:
  the object must have no other signature that counts. **`seal` refuses a retired key** (it is not adopted). The walk that decides this is made once per point per run, and only when an object a retired key
  signed is judged.
- **The way on after an earlier point is in place, from the point; nothing re-signs history** (0.69.0: it replaces the sound-copy sequence, which copied the old tip's files and so could carry a thief's change back). **A retired key's point only moves earlier** (`retire --key-id K --at …` of a retired key writes a tag-5 record, format 11; every recorded point must reach a block of K for it to count). After `retire --at` an earlier point, **a ref whose history passes through an object K signed after it fails `verify` for good**: the object stays in that ref's history. What recovers the work is a new branch from the point's block under an adopted key, the refs that hold the stopped work closed, and only what you trust committed on the new branch, **never a copy of the old tip's files**. **Run by a test, with the thief's change made only in a stopped block: it is absent from the new branch unless you commit it.** `verify`, `doctor`, `retire --plan-only` and a refused `merge`, `seal` or `branch create` of such a block name the way on, the effective point and the transition that moved it; the commands, step by step, are in [Troubleshooting](../guide/troubleshooting.md#moving-a-retired-keys-point-earlier-needs-repository-format-11-and-the-other-refusals-of-a-retired-keys-point-0690).
- **`--plan-only` first.** `retire --plan-only` and `remove --plan-only` print, **by object kind** (`block`, `ref-state`, `tag`, `ref-update`), what would stop verifying and **every ref that holds it**, and
  write nothing. At the default point `retire --plan-only` says nothing would stop verifying. The plan is the verdict `verify` gives afterwards, kind by kind (a test holds it). The plan also says how many of what it counts only closed branches reach (`of these, N only closed branches reach`): `verify` lists those as set aside and does not fail on them.
  `remove --plan-only` also names **the branches writers will then refuse to build on** and that `retire` keeps what the key signed, and
  `remove` itself names those branches after it removed the key. Listing them never stops a removal: if the history cannot be read, the command says the
  list is missing. `remove` therefore reads the history first, and the time grows with the number of blocks.
- **Without the chain** (a bundle, an archive, `sync`), **a retirement is local to the repository that recorded it**: nothing is adopted from an artifact, and a receiver that has not adopted the key
  still sees its signatures as unadopted ones.

**What each consumer case gets, and what stays impossible** (RFC 172 §5):

| case | served by | what stays impossible |
|---|---|---|
| inklkunn 1: a rotation, the old key not kept adopted | `prikk trust maintainer rotate --from K1 --to K2 --public-key HEX`, or a hand-over K1 signs: `prikk trust statement rotate`, then `prikk trust apply` | **Without the chain, a receiver must still adopt K1 to verify old blocks**: a retirement is local. |
| inklkunn 2: a lost key as a recorded state | `prikk trust maintainer retire --key-id K --reason lost` (unsigned) | **A lost key cannot sign its own retirement.** The record is unsigned, made by whoever can write the repository. |
| inklkunn 3: a stolen key, from a point on | `prikk trust maintainer retire --key-id K --at heads/main=<last good block> ...` (every ref that matters; the rollback rule holds), after `--plan-only` | **prikk cannot know when the theft was.** Work the key legitimately signed after the point stops verifying, and the way on in place recovers it (above); a point set too late is **moved earlier** with `retire --key-id K --at …` (format 11), never later. |
| inklkunn 4: permanent removal, re-created and re-signed | a new repository is a new root | **Linking the old to the new: repositories have no identity.** |
| planeter 1: `remove` fails `verify` | `retire` at the default point keeps every existing object verifying; `remove --plan-only` says first what removal would stop | `remove` keeps its meaning. |
| planeter 2: every key lost: is the repository frozen? | **never frozen:** an unsigned record is always possible (`add` a new key, then `retire` the lost one) | Whoever can write `.prikk` can do it: that is the trust boundary, not a defect. |

## Retiring an AUTHOR Key, and Work Taken Back (format 12)

**An author key can be retired in one repository of format 12. No other repository learns of it, and an archive does not carry it. prikk has no revocation that reaches other repositories, no rotation and no expiry for author keys.** Only `trust export` and `trust import`, which you run by hand, carry a retirement, to a fresh repository of format 12.

**What is retired, and what that says.** `prikk trust author retire --key-id ID` appends **one record to the trust chain** (`RetireAuthor`, chain tag 6: the id, the public key recorded for it, the point, the reason; unsigned, as the one-step verbs write theirs) and refuses unless the repository is format 12 and has a recorded AUTHOR key under the id. **It is not a second kind of authority:** an AUTHOR key still confers none, and what a retirement changes is only what the repository says about a patch. A patch whose AUTHOR signature verifies, and whose key this repository retired **by its id or by the key it verifies against** (the same seed under another id is retired too), reads `retired` where it read `sound`, **when no local branch holds it** (queued, pending after a `sync accept`, received); `invalid` and `unverifiable` stay; work on a local branch stays `sound`, whoever wrote it, because the point is *from now*. `retired` is shown beside the work and refuses nothing (`verify` prints nothing for it, and whoever seals decides, so the text of `sync accept` and `sync pending` says it in one line for each retired key that has work there, and the JSON and `show <patch>` say it per patch). **`commit` and `rollback-draft` refuse to sign with the key**, under the lock and before the first write, **in the store and not only in the command**. There is no un-retire. **`sync pending`, `sync accept` and `status` need no walk of history; only `show` of a patch that a held block names does** (measured at 10,000 states in the report of the release, under 0.3 s).

**What it does not do.** **It is local to the repository that recorded it.** Nothing is adopted from an artifact: a retirement never travels in a bundle, an archive or a sync artifact, so another repository, another machine of yours, and anybody you sent work to call the key's work `sound` until they retire it too. A repository made from an archive calls pending work under a retired key `sound` unless it was given the trust record first (`trust export`, `trust import`), and `archive export` says so. **It does not stop the holder of the seed from signing** elsewhere. It stops this repository from vouching for the name and this machine from using it.

**What a prikk older than 0.72.0 does.** It refuses a format-12 repository at open, and it cannot read a trust record that holds a retirement (`trust import`: *not a trust-record file: a chain record is not exactly one sound frame*; nothing written; run with 0.65.0 to 0.71.0).

**Work taken back (`prikk sync unaccept`) is a local fact in a file nothing signs.** `.prikk/unaccepted.container` is one framed, append-only log (one record for each command: the claims taken back, or the claims brought back by `sync accept`; the last record about a claim decides). **Damage is detected and never read as *nothing was taken back*:** a record that does not decode, a missing file at format 12, and an incomplete record at the end each refuse the commands that must know (`sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept`, `archive export`), and `verify` exits `1`. **What it does not detect:** the log is not signed and not chained, so a person who can write `.prikk` can truncate it at a record boundary (to nothing, say) and the work taken back is pending again. Nothing is sealed by that: `sync seal` still needs the MAINTAINER seed, and what it seals is what the maintainer chose. The same person can edit any other local file the same way; the log adds no protection against that, and does not claim any.

## Statements: a Trust Change Signed Beforehand

**`prikk trust statement add|remove|retire|rotate|move-earlier … --trust-tip HASH --in-history BLOCK --out FILE` signs one trust change for one repository with no repository open** (RFC 172 §3B), and
**`prikk trust apply FILE [--format json]` appends it, reading no seed.** The two halves are meant for two machines: the one that holds a maintainer seed reads no repository, and the one that holds the
repository (planeter's forge) holds no seed.

- **What a statement signs** is the chain's own signed record (the action, the signer, the trust tip, the block, and for a retire or rotate the point), under the preimage Series 2 documents; the file is
  a framed artifact (`PTRUSTM1`, strictly decoded). **Every value is copied by the maintainer** from a read-only command in the repository the statement is for: `--trust-tip` and `--in-history` from
  `trust maintainer list`'s `for a statement:` line, a point from `retire --plan-only`'s `for a statement: --at …` line. **`--in-history` is required.**
- **What a statement covers:** *it applies where the trust record is this one and a local branch or tag holds block B: this repository and its copies.* **A copy shares its original's trust tip until
  either moves, so a statement made for a copy is also a statement for the original**: that is by design, and why only an explicit command writes one. **Two unrelated repositories can share a trust tip**
  (two set up from one key directory, no transition since); the block is what tells them apart: it is in the history of one and not of the other, so the statement applies to the first and is
  refused by the second (`block-not-in-history`).
- **`apply`'s checks, in order, all before the first write** (a refusal leaves `.prikk` byte for byte as it was; each has a `refusal-v1` id): format 9 to 12 (`chain-needs-upgrade`); the file decodes
  (`input-undecodable`); **the signer is adopted at this repository's current trust tip, not removed and not retired** (`statement-signer-not-adopted`) **and the signature verifies**
  (`statement-signature-invalid`: a changed file, or another key); **the statement's trust tip is this repository's** (`statement-trust-tip-mismatch`: a replay into a later state, or a reordering);
  **a local branch or tag holds the block** (`block-not-in-history`: a block only `remotes/` holds does not count); **the action is valid now**, by the one-step verbs' rules (`statement-action-invalid`,
  or the verbs' own ids). Then one append. **A repeat after a kill finds the statement's own record last and writes nothing**; any other repeat finds the tip moved and is refused.
- **`verify` checks the signature, the block id included, and never re-checks that the block is still held.** A block that later leaves every ref's history (a ref moved back) must not turn a past
  binding into a finding no command clears.
- **What binding cannot separate, and what it does not stop.** **A copy** (a `.prikk` copy is the repository, and so is its trust tip and its history): a statement for one is a statement for the other.
  **And whoever can write the forge's `.prikk`** can write the chain directly; a statement stops a stolen web token adding a key, not that. **The forge should apply only statements signed by a key its
  repository already adopts**, which `apply` checks for it.

## Giving a Fresh Stage the Live Repository's Trust

**`prikk trust export FILE` writes a repository's whole trust record, and `prikk trust import FILE [--format json]` gives it to a fresh repository** (RFC 172 §8 item 3). It exists for planeter's
delivery, which builds a **fresh** stage (`init`, the live repository's trust, then `archive import --adopt`) so the delivered `heads/main` is adopted as the stage's own branch with nothing signed or
sealed by the forge; in a copy of the live repository `--adopt` cannot move `heads/main`.

- **What travels: the source's whole trust record, as it is.** The root epoch's policy, **every key bound** (a removed id stays bound to its first key), in adoption order, and **the chain's records,
  byte for byte, signed records included.** The stage then answers every trust question as the source does: the same adopted set, the same bindings and retirements, **the same trust tip** (a test
  compares `trust maintainer list --format json` on both). **It carries no history and no seed**, and `export` reads no seed. A source that was never upgraded (no chain) exports its root epoch; a
  format-9 one exports both.
- **An export is one read.** `export` takes no lock: it reads the policy, the chain and then the key container once, in that order, and the file is that state, so a trust change that lands beside it is
  either in the file or not, never half of each. Every writer appends the keys, then the policy, then the chain, so the one read may hold **a key that is bound and not adopted** (a kill between the two appends of
  `add` leaves the same), and never a policy that names a key the file lacks. Such a file imports: the stage binds the key and does not adopt it.
- **`trust import` only into a repository with no trust record** (made by `init`, before any `trust maintainer add`; `setup` writes one): `trust-record-exists` otherwise, writing nothing. **A repository whose
  record merely is a prefix of the file's** (every repository a file was exported from, at an earlier state) **is refused too**: the exception is **an import this file started**, which a journal says (below). **A file with a chain needs a format-9 stage** (`chain-needs-upgrade`, naming `prikk format upgrade`); a file with none
  imports into any format. **Every check comes before the first write**: the file decodes (`input-undecodable`), and **the imported chain derives** (`imported-chain-does-not-derive`) by the function every reader
  uses. It prints each key and where it stands, the transitions and the trust tip. **What the derivation checks is that the file is well-formed and that its chain derives (links and signatures); it does not check who made it,
  so importing it is trusting it whole.**
- **A repeat after a kill completes an import this file started, and only that.** "The repository holds a prefix of this file's record, so finish it" could not tell an interrupted
  import from a working repository that was copied before a key was added, and would adopt that key. **The import writes a journal, `.prikk/trust/import.journal`,
  before its first write (atomically; it names the SHA-256 of the file) and removes it after its last**; no other command reads it. The writes are ordered (the key container, the policy snapshot, each chain
  record), so every state a kill can leave is: nothing; the journal and nothing else; the journal and a prefix of this record; or everything and the journal. **The same file completes the last three (the last
  by removing the journal and writing nothing else); a different file is `trust-record-exists`, and so is a repository that holds a record and has no journal of this file's.** A repository that holds exactly this
  file's record and no journal is a repeat of a finished import and writes nothing (exit 0). **`prikk doctor` reports a journal left behind (`PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`, a warning; `verify` does not): the hash the journal records, and the two ways on, `prikk trust import` of the same file (it completes the import, or removes the journal when everything was written) or a new stage by `prikk init`; the refusal of a different file names the same two.** It reports one placed by hand beside a whole record the same way and does not judge how it got there; there is no command that removes the journal, because removing it by hand over a prefix leaves a stage that refuses every file. A torn tail names `prikk doctor --repair-tails`. A kill inside the journal's own atomic write can leave a temporary
  file, which `doctor --remove-stale-temps` clears.
- **It keeps a label as it is.** An id of the derived shape that is not its key's own, which an old repository may hold, imports with the binding it had, **marked as `trust maintainer list` marks it**, and nothing is
  re-added (`trust maintainer add` would refuse it).
- **`trust import` is a deliberate adoption.** It adopts keys from a file, so **import only a file you exported from the repository you mean, as you would type its keys**: the file is exactly as trustworthy as
  the person who hands it over, and `trust import` checks that it is a record that derives, not whose it is. **Nothing else adopts from it** (RFC 172 §8 item 2 stands): `archive import`, `bundle import`
  and `sync accept` refuse it as not their artifact, `trust apply` refuses it as not a statement, and an archive or a bundle from a repository with a chain, a retirement and a rotation leaves the
  importer's adopted set, trust containers and trust tip as they were (tests hold each).

## Nothing is Built on Distrusted History

**A command that carries history forward first asks whether all of that history is trusted**, with `verify`'s own check, and refuses before it
writes anything. The refusal's `refusal-v1` id is `history-not-trusted`; none of these commands has a `--format json` form, so the id is typed
and never printed. The commands:

- `seal` and `sync seal` (the target branch);
- `merge` (both sides);
- `branch create` (what `--from` names);
- `tag create` (what `--target` names) and `sync adopt-tag` (the tagged block);
- `bundle import --adopt` and `archive import --adopt`, which do not fail: the delivered branch is kept under `remotes/` and the report says why.

**A name is judged by the states that put it there; a block id by the block.** `branch create --from heads/<name>` and `tag create --target
heads/<name>` judge the branch's states and their log records as well as every block they reach, so a branch a removed key moved is refused even where
its block is signed by a key that counts: where it points is that key's statement. `--from <block id>` and `--target <block id>` judge the block and
its ancestry only, and `sync adopt-tag` judges the received tag's block.

Everything else stays allowed: `commit` and the other queue writers, `uncommit`, `branch close`, `ref complete`, imports without `--adopt`,
`sync accept`, the `trust` and `key` commands, and every reader.

**The cache.** What was judged clean is kept in `.prikk/cache/trusted-history.v1`, so a later write judges only what is new. It is keyed by the
trust tip and the `prikk` version: **after any change of trusted keys, and after an upgrade, the next write judges the whole history again** (the time grows with
the number of blocks and with the number of key retirements; the note gives no rate) and says so in one line on standard error. A damaged, torn or foreign file is a miss, never an error; `doctor` notes a
damaged one. A damaged header or a torn tail is replaced by the next write; a record damaged inside stays until `prikk doctor --rebuild-caches` removes the file
(or the trusted keys change). **`verify` never reads it.** It can always be deleted: the next write judges the history once and keeps it again.

**What it does not defend against:** an entry is believed as written. Whoever can write `.prikk/cache/` can make an entry that lets a write
through; `verify` still reports the record.

## What Seal Checks

Seal requires `--allow-no-audit`, a valid local branch ref, a non-empty active WAL, valid active ref
metadata matching the requested ref, and no trailing partial WAL bytes. It verifies that the configured
MAINTAINER signer matches the repository-local trust policy before publication. It then persists Patch
objects, signs and writes the Block and RefState, durably appends the ref pointer as the commit point, appends
exactly one signed RefUpdate, confirms pointer/log agreement, and clears active state. An exact
interrupted publication is finished by `seal`'s retry or by `prikk ref complete <ref>` (RFC 165 R4); the
completing key must be an adopted maintainer key, and the original signer is not needed (see the gated
operations list above, which names `prikk ref complete`).

**How seal derives the state it signs.** It starts from the nearest checkpoint snapshot on the derivation line
and folds the blocks after it, comparing each folded block's state root with the root that block signed. A
checkpoint is used only if this repository has replay-verified it (the record in `.prikk/cache/`), a maintainer
key it has adopted signed it and the signature verifies, its manifest validates, and it is at most 63 blocks back;
otherwise seal replays the whole lineage. **The record is a rebuildable local file and decides only *which*
authenticated checkpoint to use, never whether one is authentic.** What remains is a trusted maintainer who signed
a wrong root, together with write access to `.prikk/cache/`. Below the checkpoint seal still checks that every
block and patch is present, of the right type and schema, decodes, has the right shape, and that the lineage reaches
its first block, and it still checks a restored file against what was deleted; it does not re-read the content
of files no current file refers to, which `prikk verify` checks.

**A cold `commit`'s baseline uses the identical checkpoint and the identical admission
rule.** The same four conditions above decide which checkpoint a cold commit's baseline may start from, and a
live file's kind, seeded from that checkpoint's own manifest, is therefore one an adopted maintainer signed,
not merely one a reader happened to check. The residual is the same: a trusted maintainer who signed a wrong
root, together with write access to `.prikk/cache/`. Below the checkpoint, a cold commit does not re-read the
content of a file it does not itself touch; `prikk verify` does.

**`prikk show <block>` uses the identical checkpoint and the identical admission rule.** The state
a block's own patches fold onto (and, for a patch named through a recognition claim, the state at the claim's
anchor) comes from the same function `seal` uses, with the same four conditions; where none holds, `show` replays
the whole lineage, and nothing makes `show` answer where that replay would refuse. What `show` prints is
byte-identical either way. The residual is the same one.

Current seal does not run audit plugins, evaluate attestation policy, perform semantic merge, publish
multi-parent merge Blocks, or provide remote trust distribution.

## What Verify Checks

`prikk verify` is read-only. It checks persisted object placement and identity, envelope decoding,
Block references, ref pointer/log consistency, active WAL records, active WAL metadata health,
rollback-draft structure for active and sealed rollback-marked Patches, and publication trust for
Block, RefState, RefUpdate, and locally-published Tag envelopes against the repository-local
maintainer trust policy. A received, not-yet-adopted tag's own signature is deliberately not part of
this check — see [Trust Roots and Roles](#trust-roots-and-roles) above. A stored `Block` or `RefState` that nothing in committed state reaches (no local ref, received
pointer, queued patch, or sealed block descending from them) has its publication trust check skipped
entirely, rather than checked and potentially failed — reported instead as a counted, non-blocking
**unreached object** warning. `RefUpdate` and locally-published `Tag` envelopes are unaffected; their
own publication trust is still checked regardless of reachability. The
unreached-object count covers `Patch` and `Blob` as well (neither type has a publication-trust check
to skip in the first place — this is a presence record only for them), but the publication trust
this check skips is that of `Block` and `RefState` alone.

**Closed branches.** A `Block`, `RefState` or `RefUpdate` that **only closed branches reach**, signed by keys that do not count here (a
removed key, or a retired one past its point), is a **note** (`PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE`), counted and listed, and `verify` exits `0` for
it: set aside, still readable (`extract --ref` serves it), and no command builds on it. A record that an open branch, a tag, a received ref or any
other ref also reaches fails as before; so does an unsigned record or a signature that does not verify, on a closed branch too.

**What counts as closed here:** the branch's current `RefState` closes it **and is itself signed by a key that counts**. A distrusted record does not
decide how distrusted records are judged: if the removed key closed the branch, nothing is set aside and `verify` fails as before. A closed branch
cannot be closed again, so such a failure stays until the key counts again (`add` it back, then `retire` it, which keeps what it signed) or the
trusted history is copied to a new repository.

`verify` does not prove that a repository is globally trustworthy. **It does check every reachable
Patch's AUTHOR signatures against recorded key material (DC-53), and fails when one does not verify or
when a `key_id`'s recorded material contradicts itself** — but that is continuity, not identity.
**Every signature of a role is checked, not only the first:** an object may carry several signers
(format 7 and later), and a second AUTHOR signature that does not verify fails `verify` just as a first would; so
does a MAINTAINER signature by an adopted key on a publication object. It does not enforce AUTHOR
rotation or expiry, a threshold beyond `required = 1`, remote policy, hosted identity, or
complete crash-proof durability, and it prints nothing for a retired AUTHOR key ([Retiring an AUTHOR Key](#retiring-an-author-key-and-work-taken-back-format-12)).

**Several signers on one object.** Signatures are not part of an object's id, so two signers of the same
content produce the same id — in format 7 and later their copies merge into one stored object carrying both
signature sets. Nothing joins a stored object unchecked: `bundle import` and `sync accept` verify every
incoming signature first and refuse the whole import or exchange, writing nothing, if one fails; a
MAINTAINER signature is kept only when this repository has adopted its key, and is otherwise dropped and
reported; an AUTHOR signature needs recorded or carried key material, under unchanged trust-on-first-use
binding. `show` names every AUTHOR signer of a rename; `author_key_id` stays the first in canonical order
(key id bytes), which is ordering, not precedence — no signer on an object outranks another.

**At most 4 counted signatures per object, at the door.** Every signature `verify` checks costs a
verification, so `bundle import`, `archive import` and `sync accept` refuse — the whole operation, nothing written — any
object they would store, new or already held, carrying more than **4** counted signatures
(`MAX_COUNTED_SIGNATURES_PER_OBJECT`). Every signature counts except a MAINTAINER signature by a key this
repository has adopted that verifies; for a new object that includes non-adopted MAINTAINER, CI and AUDIT
signatures, which are still stored as carried so a later adoption can trust them. Counting stops at the
first signature past the limit, so for an object carrying many forged signatures the check runs at most five
verifications before it is refused; the refusal names the object, the count reached when counting stopped
(not the object's total) and the limit. Local writers (`commit`, `seal`, `sync seal`, rollback drafts, tags)
never check the limit and are never refused. Whether a signature arrived through an import is not
recorded, so the count is read from the object as stored, under the lock every importer takes. `archive import --adopt` also applies it to each
`RefUpdate` of the ref log the archive carries, which it republishes (0.68.0; through 0.67.0 it stored them with any number of signatures), before its first write.

**The residual.** A signer that is neither adopted here nor the operator can be refused on an object
whose set is full, and the operator's own AUTHOR signatures count toward filling it. That needs a local
AUTHOR signature on an object other signers also hold, which in practice only deterministic payloads such
as rollback drafts reach.

## Rollback-Draft Boundary

Rollback drafts are Patch objects whose payload purpose is `PatchPurpose::RollbackDraft`. Active
rollback-draft verification requires exactly one active WAL record, rejects trailing partial WAL bytes,
requires a rollback-draft Patch purpose, requires an AUTHOR Ed25519 signature, rejects the legacy
placeholder marker key id, requires 64-byte signature payloads, and compares the active payload with
the inverse Patch derived from the current ref.

This is structural and semantic validation for the supported rollback subset. It is not rollback
authorization and does not publish rollback refs. **Repository-wide AUTHOR verification is performed by
`verify`, not here** (DC-53); this path's own checks are unchanged.

## Threat Boundaries

Current protections target local repository corruption, malformed persisted data, wrong object
placement, ref pointer/log drift, active-WAL ownership drift, unsigned or untrusted publication
objects, and legacy rollback marker signatures. Diagnostics should avoid raw text spans, replacement
text, blob bytes, absolute host paths, `.prikk` private paths, signer secrets, key material, and
arbitrary object debug dumps.

**What a signature says about the worktree.** `commit` signs what it reads. Every prikk command that writes
the worktree takes the lock `commit` takes, so none of them can change it while `commit` reads. **The lock
holds only prikk:** a process of the same user that writes the worktree at the same time is not stopped by it,
and what it wrote is committed as yours. A worktree an older release left files in is [described
there](release-compatibility.md#what-older-releases-left): nothing in a repository's history tells such a commit
from an ordinary one, so read `prikk worktree-status` before the next `commit`.

**What closing a branch is, and is not.** `branch close` marks a branch; every command that would extend it
refuses until `branch reopen` opens it (see [the lifecycle](data-model-lifecycle.md#lifecycle-a-ref)), and a
publication that opens a closed ref state without keeping its target is refused at the publication itself.
**That binds the commands of this binary, not a key holder**: someone who holds a trusted signing key can
publish whatever that key may publish, a reopen included, and an older prikk may open a closed branch by
sealing onto it ([Release Compatibility](release-compatibility.md#what-older-releases-left)); `ref complete`
finishes such an interrupted publication as it was written. `branch reopen` refuses where a block anywhere in
the branch's history was sealed by a signer the repository has since removed, and accepts a signer that was
retired; the writers that carry history forward refuse the same way ([above](#nothing-is-built-on-distrusted-history)).

**What following a shared branch trusts (0.70.0).** `prikk archive import --adopt` already republished the sender's own signed records into a branch the repository lacks (since 0.68.0);
`prikk bundle import --adopt` of a bundle made with `--with-ref-log` now does the same, for a branch the repository lacks **or holds**, advancing it by
republishing them unchanged ([guide](../guide/shared-branch.md)). What it checks, before it writes anything: every new state, and every carried record, is signed by a key
this repository has adopted (a key retired *before* it signed counts for nothing, and no command makes it count); the new states extend the local tip as a fast-forward; and the history
replays. **The adopted set is an admission filter for what this repository keeps, never a trust anchor for anyone else; each client verifies against its own set.** Nothing is re-signed, so
the original signers stay on the states and on the records. **What it does not cover:** *freshness* (a shared place that withholds the newest state, or serves an older one) and *split view* (two
holders shown two different branches, seen only when they compare) belong to the transport and are not detected here; and a forge that is compromised can withhold or delay, but cannot make a
state that no adopted key signed count. A repository with no key of its own follows a branch without ever holding a signing seed; the commands that sign are named, with who runs them, in
[Security and Signing Setup](../guide/security-setup.md#a-repository-that-has-no-maintainer-key).

**What prikk does not have:** global identity trust, remote trust, hardware signing, AUTHOR key rotation
or expiry (signing under an AUTHOR key's *own* `key_id` with another key is refused, indistinguishably from impersonation,
per Core Caveats above; a new `key_id` is not restricted; retiring a key in one repository is described [above](#retiring-an-author-key-and-work-taken-back-format-12)), stable repository-format migration, multi-maintainer
thresholds (the trust store's `required` policy supports a threshold; only `required = 1` is used), hosted forge
semantics, production audit policy, and plugin execution. [Non-Goals](non-goals.md)
lists what is refused for good, such as the repository identity settled above.

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Ed25519 is the only current signing and verification algorithm. | [`prikk-crypto`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-crypto/src/lib.rs), [`signature.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-object/src/signature.rs) |
| Signature preimages bind algorithm, object type, object id, signer role, and key id. | [`signature.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-object/src/signature.rs), [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs), [`maintainer_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/maintainer_signing.rs) |
| AUTHOR signing is real Ed25519 on Patch envelopes, not a placeholder. | [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs), [`node_authoring.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring.rs), [DC-10](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-10-ROLLBACK-DRAFT-SIGNING.md) |
| AUTHOR *private* key material is read from a seed file, the one an environment variable names or else the one in the key directory (which `prikk setup` writes); it is never copied into the repository. **The public half is persisted** in the repository-local author-key container, recorded at authoring time (DC-53), because an Ed25519 signature cannot be verified without it. | [`key_material.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/key_material.rs), [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs) |
| MAINTAINER publication signing is real Ed25519 and role-bound. | [`maintainer_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/maintainer_signing.rs), [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [DC-11](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-11-MAINTAINER-TRUST-STORE.md) |
| A received tag's MAINTAINER signature outcome is checked and reported but never gates; nothing advances until `sync adopt-tag` runs. | [`tag_travel.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/tag_travel.rs), RFC 117 T4 |
| `sync adopt-tag` creates a new, locally-signed `Tag` object distinct from the sender's, gated on the receiver's own locally-trusted signer, not on the sender's signature outcome. | [`tag_travel.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/tag_travel.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), RFC 117 T4 |
| Tag adoption refuses on a name miss, a name collision among received tags, an unheld patch set, or an ambiguous patch-set resolution — it never picks. | [`tag_travel.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/tag_travel.rs), [`patch_set_digest.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_set_digest.rs) |
| Maintainer trust is repository-local, held as a set of adopted keys, with `required = 1` meaning any one adopted key's signature suffices. | [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [DC-11 FDD-04 handoff](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/DC-11-maintainer-trust-store/fdd-04-update.md) |
| Seal validates the maintainer signer against local trust before publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs) |
| `prikk trust maintainer list`/`check` read the adopted-key set without changing it; `check` exits `0` for a trusted key and `1` for a key that is not (`1` also covers an unreadable policy). | [`main.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/main.rs), [`output/trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/output/trust.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs) (`load_maintainer_trust_policy_or_empty`) |
| Verify checks publication trust for Block, RefState, RefUpdate, and locally-published Tag envelopes; a received, unadopted tag is deliberately exempt. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs) |
| Verify enforces repository-wide AUTHOR verification (DC-53): every reachable Patch's AUTHOR signature is checked against recorded key material, one `key_id` binds to one public key, and material travels with a bundle export (`PBNDL003`). It remains trust-on-first-use — continuity, not identity. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`rollback_verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/rollback/verify.rs) |
| Rollback-draft verification is structural and semantic for the supported subset only. | [`rollback_verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/rollback/verify.rs), [DC-14](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-14-ARBITRARY-SPAN-TEXT-INVERSE-ROLLBACK.md), [DC-14 FDD-04 handoff](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/DC-14-arbitrary-span-text-inverse-rollback/fdd-04-update.md) |
| Active WAL metadata integrity is part of verification and doctor diagnostics. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Durability and platform claims remain limited by current test evidence. | [DC-24 baseline recap](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/DC-24-data-model-trust-threat-docs/baseline-recap.md), [DC-24](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-24-DATA-MODEL-TRUST-THREAT-DOCS.md) |

## Provenance

This page describes prikk 0.72.0.

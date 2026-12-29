# Integrity and Recovery Diagnostics

What `prikk verify` checks and what it does not prove, how `prikk doctor` reads its results, and which repairs exist. The recovery
mechanics behind each repair are in [Durability and Crash Recovery](./durability-recovery.md); the trust model in [Trust and Threat
Model](./trust-threat-model.md); key input and maintainer trust setup in [Security and Signing Setup](../guide/security-setup.md). What to
do about a message you saw is in [Troubleshooting](../guide/troubleshooting.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- `prikk verify` is read-only.
- `verify` checks structural integrity and this repository's own publication trust; it is not a global trust proof.
- Author signatures are checked as trust-on-first-use continuity, not against a trust policy. An author key can be retired in one
  repository of format 12. No other repository learns of it, and an archive does not carry it. prikk has no revocation that reaches other
  repositories, no rotation and no expiry for author keys ([retiring an author
  key](trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12)). `verify` prints nothing for a retired author key.
- A maintainer key can be removed (everything it signed stops verifying until it is added back with its original public key, which a key retired under another id is not), retired
  from a recorded point, or rotated. There is no hardware signing, remote trust, or threshold beyond one maintainer signature.
- `prikk doctor` repairs are opt-in and narrow. Its recommendations are guidance for a person, not an automated recovery policy.
- Text output (fields, counters, severity labels, issue codes) is current CLI vocabulary, not a stable schema. `prikk verify --format json`
  prints the versioned `verify-report-v1` document and `prikk doctor --format json` the versioned `doctor-report-v1`, whose `code` is an
  open set and whose issues carry a typed `repair` where one is written (see [JSON Output](json.md)).

## Verify Scope

`prikk verify` calls the repository verification layer and prints a read-only report. It covers:

- persisted object placement by object type and canonical object path;
- object envelope decoding and recomputed object identity;
- Block payload decoding, and references to parent Blocks, Patch objects and optional snapshot Blobs;
- joint ref pointer, RefState-chain and ref-log-chain consistency;
- signed RefUpdate log record decoding;
- active WAL replay, including trailing partial WAL bytes;
- object-index and pointer-index tails and interior damage. The object index is a pure cache: a reader scans the containers when it is
  damaged, rather than refusing, so this is never a failure by itself (see [Durability and Crash Recovery](./durability-recovery.md));
- connectivity: every object a sealed Block's state, a queued Patch in any active session's WAL, or a ref tip references must exist and
  be readable;
- received (`remotes/*`) pointers: each pointer's RefState, target, required attestations and previous state (the `received-refs`
  stage);
- the active session's commit witness (acknowledged queued commits) against its WAL;
- whether active WAL Patch records already exist as persisted Patch objects;
- active WAL ref metadata health;
- active rollback-draft WAL records, and sealed rollback Blocks and Patches;
- this repository's publication trust for Block, RefState and RefUpdate envelopes, and the trust chain where the format has one;
- whether `.prikk/current-branch` resolves: a warning, never a failure, because the pointer is a default that an explicit `--ref` always
  overrides.

Object enumeration, Block and RefState reads, active-WAL replay, active metadata, ref pointers and ref logs all use the same retained
repository-root authority. Publication trust reads the exact envelopes those scans returned; it does not reopen publication paths in a
separate phase.

Publication-trust and ref-publication issues are collected separately from structural errors, so the command can fail when trust is
invalid or a blocking interrupted publication exists.

## What Verify Does Not Prove

`verify` does not prove that a repository is globally trustworthy. It judges each signature against this repository's adopted keys and
the retirement points it has recorded; it does not enforce an author trust policy, remote identity, remote trust, hosted forge policy, or
a threshold beyond one maintainer signature. `verify` neither enforces nor reports the retirement of an author key ([retiring an author
key](trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12)).

`verify` also does not prove production readiness, stable repository-format migration, complete cross-platform filesystem behavior,
semantic conflict resolution, backup coverage, or recovery from every crash shape.

**The received-ref index:** the `received-refs` stage checks each pointer the index names, and the index file's own tail and interior
damage are reported with the other appended files. What `verify` cannot see is a pointer that is absent from the index, and no doctor
switch rebuilds the index.

## Verify Output and Exit Behavior

The text report prints, among other lines, one `stage <name>:` line per stage; object, block-state, ref-file and ref item counts;
`unverifiable author signatures` (a count that never fails `verify`); checked objects, Blocks, rollback Blocks, sealed rollback Patches,
refs, ref-log records, WAL records, persisted WAL Patches and rollback draft WAL records; ref-publication issues;
`signature envelope warnings`; publication-trust records and issues; sealed Blocks; one `warning:` line per temporary file an atomic replace left; connectivity issues;
interrupted appends; unreferenced remnants; `unreached objects` and, where Patches, Blobs or Tags are reached by nothing, an
`unreached content:` line; trailing partial WAL, object-index and pointer-index bytes; one line per appended file and per
object container tail; the active WAL metadata state; the commit witness verdict; and commit-index, lifecycle-cache and merge-baseline
divergence counts. For each kind of finding it fails on, it prints one `way out [<finding>]: …` line, the same sentence `doctor`
recommends. Object findings are ordered by numeric object type and raw ObjectId bytes, then active WAL sequence, then ref-name bytes and
ref-log sequence.

The command exits `1`, and `--format json` reports `verdict.ok: false` with each condition's name in `verdict.failed_conditions`, when any
of these holds (`crates/prikk-cli/src/verify_verdict.rs`, `VERDICT_CONDITIONS`):

- `stage-failure`: a verification stage failed or did not complete;
- `item-failure`: an object, Block state, ref file or ref item, WAL record, or received ref failed; or a connectivity issue is present; or
  an appended file has interior damage. A connectivity issue is an object a sealed Block's state, a queued Patch, or a ref tip references
  that cannot be read. `doctor` fails on the same condition (`PRIKK-DOCTOR-OBJECT-CONNECTIVITY`), scoped to the active session whose
  queued Patch references it when that is the source;
- `active-wal-metadata-integrity`: a non-empty active WAL has missing or malformed active ref metadata;
- `commit-witness-integrity`: an acknowledged queued commit disagrees with the WAL in a way the WAL's sound prefix cannot explain;
- `commit-witness-substituted-earlier-record`: the acknowledgment history disagrees with the WAL's running hash at a record before the last
  acknowledged one;
- `blocking-ref-publication`: a one-transition pointer lead, matching active state retained after a completed publication, or an unproved
  pointer/log divergence;
- `publication-trust`: publication-trust issues are present. For `PRIKK-TRUST-CHAIN-BROKEN` and `PRIKK-TRUST-TRANSITION-INVALID` the way out
  (`trust-chain`, `manual`) is the sound-copy sequence; for `PRIKK-TRUST-CHAIN-NEWER` it (`trust-chain-newer`, `manual`) is to upgrade prikk, and no sound-copy sequence (0.69.0: the chain holds a record kind this prikk does not know, written by a newer prikk, and the repository is not damaged); for `PRIKK-TRUST-PUBLICATION-UNTRUSTED` on a record that carries **no maintainer signature at all** it (`publication-unsigned`, `manual`, 0.71.0) says that nobody signed it, so no key can be adopted that makes it count, and names the ways by what reaches it (`prikk received remove <ref>` for a record only `remotes/…` reaches, a new repository, or a sound copy); for `PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD` it (`retirement-point-not-held`, `manual`, 0.71.0) says that the key was retired and this repository does not hold everything the retirement's point names, so *whether the point reaches the object* is not known here (nothing is damaged), and gives two ways on in order: a delivery that holds what is not held (no key needed), and, if the point names a branch that is not given to this repository or whoever retired the key says so, to treat the object as signed after the retirement; for `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE` (a signature that does not verify, by an adopted key or a retired one) it (`publication-signature-invalid`, `manual`, 0.70.0) is no trust command, which cannot change it: `prikk received remove <ref>` where only a `remotes/` ref reaches the object, a new repository with this repository's trust record and a sound archive or bundle, or a sound copy of `.prikk/` ([Troubleshooting](../guide/troubleshooting.md)); for `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` it (`signed-after-retirement`, `manual`)
  is the way on in place from the retirement's point, not the sound-copy sequence (0.69.0; the steps are in
  [Troubleshooting](../guide/troubleshooting.md#trust), why in [Trust and Threat Model](trust-threat-model.md#retiring-and-rotating-a-key-formats-9-to-12));
- `commit-index-divergence`, `lifecycle-cache-divergence`, `merge-baseline-divergence` or `active-wal-ordering`: the named check fails.
  `commit-index-divergence` counts only an entry `commit` would trust, whose edit would be left out of the next commit; any other
  disagreeing entry is a warning. **An entry whose path no longer holds a regular file** (0.72.0; a folder, a link, a dangling link or a pipe stands there, a parent became a file, a link, a dangling link or a pipe, the file or folder is gone, or this user may not read or enter it) **is an entry whose stat does not match**: the index is a cache, `commit` does not rely on it there, `verify` and `doctor` exit `0` (0.60.0 to 0.71.0 exited `1` with *stage commit-index: failed: … stat target is not a regular file* or *Not a directory (os error 20)* and the advice *restore a sound copy*, though nothing was damaged; it showed only when the file was older than the commit's clock tick), and `worktree-status` goes on saying what stands there. A failure to read (`EIO`) stays a failure, an entry whose content was changed behind an equal stat is still found, and `doctor --rebuild-caches` reads the same way.

A structural verification error before a report can be produced also fails the command.

Trailing partial WAL bytes, trailing partial object-index bytes, object-index interior damage, trailing partial pointer-index bytes,
object container tails, interrupted appends, unreferenced remnants, temporary files and an unresolved `current-branch` pointer are
warnings: none fails `verify` by itself. An appended file's interior damage does. The object and pointer indexes are a cache and a
repairable tail, so their damage is never a failure, including when the torn entry is the newest (a reader rescans the containers for it),
but it is never silent either. An absent `current-branch` is not a warning: `verify` prints ``current-branch: not set; commands without
`--ref` use heads/main``. The recovery mechanics and the safe truncation boundary are in [Durability and Crash
Recovery](./durability-recovery.md).

## Active WAL Metadata States

`ActiveWalMetadataStatus` has six states:

| State | CLI meaning | Doctor issue |
|---|---|---|
| `MissingForEmptyWal` | Empty active WAL with no metadata. | Healthy; no issue by itself. |
| `ValidForEmptyWal` | Empty active WAL with stale but valid metadata. | Info: `PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS`; the next `prikk commit` replaces it. |
| `InvalidForEmptyWal` | Empty active WAL with malformed metadata. | Info: `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED-DEBRIS`; the next `prikk commit` replaces it. |
| `ValidForNonEmptyWal` | Non-empty active WAL with valid ownership metadata. | Healthy; no issue by itself. |
| `MissingForNonEmptyWal` | Non-empty active WAL without ownership metadata. | Error: `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MISSING`. |
| `InvalidForNonEmptyWal` | Non-empty active WAL with malformed ownership metadata. | Error: `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED`. |

Only the non-empty missing and malformed states are integrity issues. The empty-WAL states are local debris, reported as `info`: no WAL
record needs ownership for publication, and the next `commit` replaces the file.

## Doctor Scope

`prikk doctor` is a diagnostic layer over repository verification. When verification completes, doctor prints the verification report,
then issue lines with severity, code, message and recommendation, then an issue summary. When verification fails before a report can be
produced, doctor emits a verification-error issue and recommends preserving the repository before any repair.

## Doctor Issue Catalog

Doctor severities are `info`, `warning` and `error`.

| Code | Severity | Meaning |
|---|---|---|
| `PRIKK-DOCTOR-VERIFY-OK` | `info` | The structural verification scan completed; later issue lines still decide health. |
| `PRIKK-DOCTOR-WAL-TRAILING-PARTIAL` | `warning` | The default session's WAL has trailing bytes that look like an incomplete final record: everything after the last sound record, when no sound record follows it, whatever its shape ([the tail rule](./durability-recovery.md#wal-replay-and-tail-handling)). `--repair-wal-tail` truncates exactly these. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-WAL-TRAILING-PARTIAL` | `warning` | The same for a non-default active session (a directory under `active/` that no prikk command makes); `--repair-wal-tail` truncates that session's bytes. |
| `PRIKK-DOCTOR-VERIFY-WAL-RECORD-INCOMPLETE` | `error` | A WAL record failed verification, including a partial frame with a sound record behind it (damage, not a tail); the message says how many sound records follow. No repair switch touches it. |
| `PRIKK-DOCTOR-OBJECT-CONNECTIVITY` | `error` | An object a sealed Block's state, a queued Patch, or a ref tip references cannot be read. Scoped to the active session whose queued Patch references it, when that is the source; no repair switch touches it. |
| `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND` | `warning` | An object container has a frame that does not parse. If connectivity reports a missing object of this container's type, the message names it as possibly held by that frame and says not to treat it as a harmless remnant; the connectivity finding is what needs repair. Otherwise no repair is required: an interrupted append that nothing needs was never committed. |
| `PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL` | `warning` | An object container ends in an incomplete final frame. No automated repair; connectivity reports whether anything needs what the frame may hold. |
| `PRIKK-DOCTOR-UNREFERENCED-REMNANT` | `warning` | A stored object references a missing object, but nothing reachable from committed state needs it. The message reads `object <owner> references missing <role> <id>`. Harmless; re-running the import that wrote it makes it whole. |
| `PRIKK-DOCTOR-STALE-TEMP-FILES` | `warning` | Temporary files an atomic replace left remain, whose writer is judged gone (made on this machine, its pid not running). `prikk doctor --remove-stale-temps` removes them (plan first); each destination holds the real bytes, so nothing is saved or lost. |
| `PRIKK-DOCTOR-UNJUDGEABLE-TEMP-FILES` | `warning` | Temporary files remain whose writer cannot be judged from their names (another prikk, another machine or pid namespace); `manual`: `--remove-stale-temps --force` is a person's decision. |
| `PRIKK-DOCTOR-OBJECT-INDEX-TRAILING-PARTIAL` | `warning` | The object index has trailing bytes that look like an incomplete final record. The object index is a pure cache, so this is never a failure; `--repair-index` rebuilds it. |
| `PRIKK-DOCTOR-OBJECT-INDEX-INTERIOR-DAMAGE` | `warning` | The object index has an interior record that failed to decode. Not a failure, for the same reason; `--repair-index` rebuilds it. |
| `PRIKK-DOCTOR-POINTER-INDEX-TRAILING-PARTIAL` | `warning` | The pointer index has trailing bytes that look like an incomplete final record. `--repair-pointer-index-tail` (or `--repair-tails`) truncates exactly these. A damaged pointer-index entry is `PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE` instead. |
| `PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL` | `warning` | One of the appended files `--repair-tails` covers (every file but the WAL and the pointer index in the list under [Doctor Repair Boundary](#doctor-repair-boundary)) has an incomplete final record. `--repair-tails` truncates exactly these bytes. |
| `PRIKK-DOCTOR-APPENDED-FILE-INTERIOR-DAMAGE` | `error` | One of those files has a record that fails to decode. `--repair-tails` refuses it rather than guessing which bytes are safe to remove. For the trust chain, its witness and its anchor the way out is the sound-copy sequence: a repair would change what is trusted. For the log of work taken back it is `prikk doctor --unaccept-all --plan-only`, then `prikk doctor --unaccept-all`: nothing of the sealed history is damaged, and the refusal of `--repair-tails` names it. |
| `PRIKK-DOCTOR-RETIRED-SLOT-TAIL` | `warning` | A compacting container's retired slot has an incomplete tail, left by a compaction that was cut short. The live slot and the generation log are sound, and no reader uses this slot; the next compaction of that container overwrites it. |
| `PRIKK-DOCTOR-GENERATION-LOG-DEDUCED` | `warning` | A compacting container's generation log names no live slot, and the slot was deduced from the entries. Nothing refuses. For the ref pointer index the recommendation is the rebuild (`compact --pointer-index` refuses in this state); for the received index and the trust policy it is that container's `compact`, which saves the slot it overwrites and the generation log as one recovery run first. |
| `PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS` | `error` | A compacting container's generation log is lost, and its two slots fit two different, equally honest histories: not damage. Printed first, before the `*-INTERIOR-DAMAGE` rows below, the current-branch warning, and any `VERIFY-STAGE-INCOMPLETE` error the same ambiguity causes. The recommendation names the rebuild for the ref pointer index, and `compact --keep-slot` (a person's choice) for the others. |
| `PRIKK-TRUST-CHAIN-BROKEN` | `error` | The trust chain has a record that does not decode, does not link (a wrong `seq`, a previous hash that is not the record before it or the root epoch's), or cannot apply; or the chain file is missing, shorter than its witness, holds another record at a recorded length, or is more than one record ahead of its witness. Blocks `verify`; every reader and writer of the adopted set refuses. The way out is the sound-copy sequence. |
| `PRIKK-TRUST-CHAIN-NEWER` | `error` | The trust chain holds a record kind this prikk does not know (0.69.0): **a newer prikk wrote it, and the repository is not damaged.** Blocks `verify`; every reader and writer of the adopted set refuses. The way out is to upgrade prikk before restoring or changing anything here: a copy from before the record, restored under the sound-copy advice, would bring back whatever trust the record narrowed. |
| `PRIKK-TRUST-TRANSITION-INVALID` | `error` | A signed transition's signature does not verify against the key adopted at that point, or its statement names another trust tip. Blocks `verify`; the way out is the sound-copy sequence. |
| `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED` | `warning` | An id was retired or removed, and its public key is still adopted as another id (a pair an earlier prikk allowed): the retirement or removal ended only that id, and the key still seals, and what it signs counts, as the other. The message names both ids and how the first ended; the recommendation is `retire --key-id <other>` (or `remove --key-id <other>`, after `--plan-only`), or, where the other id holds the only adopted key, `key generate` and `rotate --from <other>` (the key from `key generate --out <path> --role maintainer`, or on Windows from `key generate`). Two ids that are both adopted get no line. Exit unchanged. |
| `PRIKK-DOCTOR-ANCHOR-NOT-READ` | `warning` | A format-9 repository holds the trust chain's anchor, which format 9 checks the chain against and never adds to: an upgrade to 10 stopped before it wrote the marker, or the marker says an earlier format than the repository had. `prikk format upgrade` moves it to format 10. |
| `PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE` | `error` | The ref pointer index has a damaged entry. Printed first, before the current-branch warning and any `VERIFY-STAGE-INCOMPLETE` error the same damage causes (each of those names this code instead of "inspect the failing stage"). The recommendation names `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`. |
| `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` | `info` | A ref's pointer leads its log while the command publishing it is still running (its lock names a process that appears to be running). `verify` exits `0`. The same bytes with a holder that is gone, or that cannot be judged, are `PRIKK-VERIFY-REF-POINTER-LEADS-LOG`. The recommendation is to do nothing and run `verify` again when the other command finishes. |
| `PRIKK-DOCTOR-RECEIVED-INDEX-INTERIOR-DAMAGE` | `error` | The received index has a damaged entry. No repair exists; the recommendation names a copy of the whole `.prikk/` directory from a backup, never a single file. Printed first, as the pointer-index row above. |
| `PRIKK-DOCTOR-TRUST-POLICY-INTERIOR-DAMAGE` | `error` | The trust policy container has a damaged snapshot. No repair exists; the recommendation names a copy of the whole `.prikk/` directory from a backup, then re-applying every trust change made since (an older copy could re-trust a removed key). Printed first, as the pointer-index row above. |
| `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MISSING` | `error` | The default session's WAL has records but its ref metadata is missing. |
| `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED` | `error` | The default session's WAL has records but its ref metadata is malformed. |
| `PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS` | `info` | The default session's WAL is empty but stale valid ref metadata remains. |
| `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED-DEBRIS` | `info` | The default session's WAL is empty but malformed ref metadata remains. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MISSING` / `-MALFORMED` | `error` | The same two conditions for a non-default active session; the message names the session. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-DEBRIS` / `-MALFORMED-DEBRIS` | `info` | The same two debris conditions for a non-default active session. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-UNREADABLE` | `error` | A non-default active session's ref metadata failed to read. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-WAL-UNREADABLE` | `error` | A non-default active session's WAL failed to read. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-STALE` | `info` | The session's acknowledgment history is stale (an older binary's seal drained the queue it covered). No action; the next commit or `--repair-tails` replaces it. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE` | `error` | A queued commit the session was told had succeeded is damaged. The default session's message names `--discard-damaged-commits`. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-LOSS` | `error` | An acknowledged queued commit is no longer present. The default session's message names `--discard-damaged-commits`. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-RECORD` | `error` | The record at an acknowledged sequence does not match the commit that was acknowledged. Not a crash shape; no switch, and a copy is the way out. Where nothing is published there is no copy of sealed history to restore: it says to keep the directory, run `prikk setup <new-dir>`, copy the files there and commit them again. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-UNKNOWN` | `error` | The queue has an unexplained tail, and the acknowledgment history is unreadable, so the tail cannot be shown to be a crash leftover. The default session's message names `--discard-damaged-commits`. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-DAMAGED` | `warning` | The acknowledgment history is unreadable, but the WAL it covers is wholly sound. The default session's message names `--repair-tails`. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-OWNERSHIP-MISSING` | `error` | The active ref metadata names an owner the acknowledgment history does not recognize. The default session's message names `--restore-queue-target`. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-*` (`STALE`, `ACKNOWLEDGED-DAMAGE`, `ACKNOWLEDGED-LOSS`, `SUBSTITUTED-RECORD`, `UNKNOWN`, `DAMAGED`, `OWNERSHIP-MISSING`) | as above | The same conditions for a non-default active session, with the session named in the message and the same severity. Their recommendations name no repair switch. |
| `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-UNREADABLE` | `error` | A non-default active session's acknowledgment history failed to read. |
| `PRIKK-DOCTOR-MISSING-REQUIRED-DIRECTORY` | `error` | A directory the repository layout requires is missing. |
| `PRIKK-DOCTOR-REQUIRED-DIRECTORY-WRONG-TYPE` | `error` | A required directory name is occupied by something that is not a directory. |
| `PRIKK-DOCTOR-REQUIRED-DIRECTORY-UNREADABLE` | `error` | A required directory could not be read. |
| `PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE` | `error` | A verification stage failed, or was not attempted because an earlier stage failed under `--stop-on-first-error`. When one of the `*-INTERIOR-DAMAGE` issues or `GENERATION-LOG-AMBIGUOUS` is also present, the recommendation names that code, decided by that issue's typed field. Otherwise it says that the issues listed with it name the cause and its command, and that when none does, no command repairs it in place, followed by the sound-copy sequence. |
| `PRIKK-DOCTOR-VERIFY-OBJECT-INCOMPLETE`, `-BLOCK-STATE-INCOMPLETE`, `-REF-FILE-INCOMPLETE`, `-REF-ITEM-INCOMPLETE` | `error` | One item of that kind failed verification. |
| `PRIKK-DOCTOR-VERIFY-OBJECT-OUTSIDE-VERSION-RULE`, `-BLOCK-STATE-OUTSIDE-VERSION-RULE` | `error` | An object, or a block's state, failed verification because a path in it is outside what this version of `prikk` accepts: not damage. The recommendation says no repair is needed and to read it with a newer version of `prikk`, in place of `preserve the repository and inspect the failing object`, which the `-INCOMPLETE` codes give for real corruption. |
| `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE` | `warning` | A Block whose state this version cannot re-derive because a path in its history is outside what this version accepts, and that nothing reaches (for example after `received remove`), or a block above one of those. Like every unreached object it is a warning: `verify` exits `0`. The same block while something reaches it is the `-BLOCK-STATE-OUTSIDE-VERSION-RULE` error, and an unreached block whose state root does not verify is `-BLOCK-STATE-INCOMPLETE`. The bytes stay. |
| `PRIKK-DOCTOR-VERIFY-HISTORY-NOT-REPLAYED` | `warning` | A Block that **does not replay** (its state root does not recompute, or a well-formed operation does not apply to the state under it) and that no local ref, tag, queued work or retirement point reaches (0.71.0), whether a received ref reaches it or nothing does. It is not this repository's own history and not trusted, so it is a note: `verify` exits `0`. Where a received ref reaches it, its files can still be read (`prikk cat --ref remotes/<ref>`, `prikk extract --ref remotes/<ref>`) and `prikk received remove` takes the pointer; where nothing reaches it there is no ref to remove, and the bytes stay. The same block while a local ref reaches it is a failure; a wrong shape, a patch that does not decode, an object it needs that is not held or cannot be read, a changed checksum and a changed id are never excused; and while the reachability walk is unfinished nothing is excused. |
| `PRIKK-DOCTOR-UNREACHED-CONTENT` | `info` | One or more Patches, Blobs or Tags (a received tag whose ref was removed; 0.71.0) that nothing reaches: content left behind by a commit taken back (`prikk uncommit`), a received ref removed, a rolled-back block, discarded commits, or an import that was refused or interrupted after its objects were written. Nothing was published under them, so there is no trust to check: they do not change what `verify` trusts, they are still in this repository's store, and no command removes them; `prikk archive export` leaves them out of a copy (0.71.0). One finding for all of them, with the count; `verify` prints the same sentence as an `unreached content:` line, and `verify --format json` lists each under `unreached_objects`. A Block or a RefState that nothing reaches is `PRIKK-DOCTOR-UNREACHED-OBJECT` (`warning`). |
| `PRIKK-DOCTOR-SEALED-PATH-COLLISION` | `warning` | A sealed tip block (reached, and no block derives its state from it) holds two paths that are one name under this version's Unicode case folding and normalization. The history is valid and `verify` does not fail it; `extract`, `checkout` and `branch switch` refuse to write both. Rename one with `prikk mv`, then `commit` and `seal`. One finding per distinct pair; `verify` prints the same sentence and a `sealed_path_collisions` array under `--format json`. |
| `PRIKK-DOCTOR-NON-ASCII-PATH-IN-OLD-FORMAT` | `warning` | A format-6 or format-7 repository holds a stored patch that names a non-ASCII path, which format 7's own rule says it holds none of. The repository reads clean and works, so `doctor` exits `0`; a prikk that knows only format 7 meets history it cannot read. `prikk format upgrade` moves it to the current format. `verify` prints the same sentence as a `warning:` line and a `non_ascii_paths_in_old_format` array under `--format json`. |
| `PRIKK-DOCTOR-CURRENT-BRANCH` | `warning` | `.prikk/current-branch` is malformed, names a branch that does not exist, or names a closed branch. [Troubleshooting](../guide/troubleshooting.md#branches-and-refs) gives each message and its way out. **Malformed or missing branch:** every `--ref` default refuses until it is fixed, while an explicit `--ref` still works; the recommendation is `prikk branch switch heads/<name>` to a branch that exists and is open, or, where none is, `prikk branch create heads/<new> --from heads/<name>` and then the switch. In a repository with no published ref it is `prikk branch switch heads/main` alone when nothing is queued or the queue is `heads/main`'s, and `prikk seal --allow-no-audit --ref <owner>` then `prikk branch switch <owner>` when the queue belongs to another ref or the worktree record is behind it; where that queue is damaged or has lost its owner, it names the repair first, or says that no command repairs the queue. **Closed branch:** the message is *the current branch heads/\<name\> is closed*, and only a writer's default refuses (`commit`, `seal`, `rollback-draft --append-inverse`); the recommendation names `prikk branch switch` to an open branch or `prikk branch reopen heads/<name>`. |
| `PRIKK-DOCTOR-PROVISIONAL-WORKTREE` | `warning` | The worktree was materialized from a snapshot and is not replay-verified. `prikk verify` clears it. |
| `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION` | `warning` | A checkout or branch switch stopped part-way, so `commit` refuses until it is finished. The recommendation names the command that finishes it, as `commit` does. |
| `PRIKK-DOCTOR-INTERRUPTED-IMPORT` | `error` | An `archive import` did not finish (the message names its id): it may have written some objects, and where it published a branch the message says so (*it has published heads/main and written 3 file(s) into the worktree, and has not reached its commit point*). It was killed, the machine was lost, or the disk stopped it: a refusal (a file that changed under the import, a landing that would be refused) cuts the import back before it exits and leaves nothing for `doctor` to name, unless the cut itself was killed. The recommendation is to run the same import again, or `prikk doctor --cancel-import <id>`, after clearing the locks a stopped import left where no holder is running. **Where the journal does not read** (not empty, and too short, a checksum that does not match, or not a journal), the message says so and the recommendation is only `prikk doctor --cancel-import <id>` (the id is the first 16 hex characters of the SHA-256 of the journal's bytes): *run the same import again* does not apply, because there is no journal to resume. |
| `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE` | `error` or `warning` | A commit-index entry (`.prikk/cache/commit-index.v2`) whose size, times and identity still match its file records a content hash the file's bytes do not produce. One issue per path, naming the recorded and actual hashes. **`error`** (exit `1`, as `verify` fails on it) where `commit` would trust the entry: its hash is the current branch's, so the file's edit would be left out, or there is no branch or queue to judge by. **`warning`** otherwise: `commit` reads the file again. Neither refuses a `doctor --repair-*`: the index is a cache that holds no history. `prikk doctor --rebuild-caches` cures both (it reads each file once, under the lock `commit` takes). |
| `PRIKK-DOCTOR-LIFECYCLE-CACHE-DIVERGENCE` | `warning` | The lifecycle-state cache (`.prikk/cache/lifecycle-state.v1`) disagrees with an independent replay of the block it claims to represent, the divergence `verify` fails on. Derived state that holds no history; `doctor` exits `0`. `commit` trusts this cache for an incremental step and replays in full only every 64 steps, so the recommendation is `prikk doctor --rebuild-caches` before your next commit. |
| `PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED` | `info` | One code, three cases, each in its own words: the cache of history already judged clean (`.prikk/cache/trusted-history.v1`) is damaged; what is at its path is not a file; or it could not be inspected. It stops nothing and grants nothing, and `verify` does not read it. A damaged header or a torn tail is a miss, and the next write replaces the file. A record damaged inside stays, and so does this note, until `prikk doctor --rebuild-caches` removes the file (`--plan-only` lists it first) or the trusted keys change. Something prikk did not write at that path (a directory, a symbolic link) is noted in words that name no command: `--rebuild-caches` refuses it and removes nothing, so move it out of the way. An entry prikk could not inspect is noted as *could not be inspected*, never as damaged, and `--rebuild-caches` refuses it; make it readable, then run the command. |
| `PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE` | `error` | A merge block records a baseline that is not a common ancestor of its two parents: a false signed claim. Repository-wide; no command rewrites signed history, so the way out is a sound copy. |
| `PRIKK-DOCTOR-ACTIVE-WAL-ORDERING` | `error` | A record of the active WAL has a sequence not greater than the one before it. Scoped to the `default` active session. Sealed history is not affected; `--discard-damaged-commits` does not clear it. |
| `PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-EARLIER-RECORD` | `error` | The last acknowledged record is sound, but a record before it was substituted: the acknowledgment history's running hash disagrees. Scoped to the `default` active session; not a crash shape. Where nothing is published it says to keep the directory, run `prikk setup <new-dir>`, copy the files there and commit them again. |
| `PRIKK-DOCTOR-RECEIVED-REF-DAMAGED` | `warning` | A received ref (`remotes/…`) failed verification. A pointer to what another repository sent, not local history. The way out is `prikk received remove <ref> --plan-only`, then `prikk received remove <ref>`. |
| `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND` | `warning` | The worktree already holds the current branch's files where `.prikk/worktree.baseline` describes another state, as a `branch switch` by an older prikk that stopped before writing the record leaves it ([Release Compatibility](release-compatibility.md#what-older-releases-left)). Over a record that says nothing was written here, the finding needs only one file of the branch to be present; the switch then also writes the branch's missing files, and refuses over one you changed, naming it. Shown only with no marker set and an empty queue. `prikk branch switch <the current branch>` brings the record up to date; `verify` does not report it; `doctor` exits `0`. |
| `PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED` | `warning` | `.prikk/worktree.baseline` is absent, empty, unreadable, or names a Block this repository does not hold, so `commit`'s guard against a worktree behind its branch is off. Shown only when `prikk branch switch <the current branch>` would restore it (the worktree is clean against the branch); that command writes the record and changes no file. `verify` does not report it; `doctor` exits `0`. |
| `PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL` | `warning` | `.prikk/trust/import.journal` is present: a `trust import` was killed, or the file was placed by hand. Names the hash the journal records and the two ways on: `prikk trust import <the file>` (which completes it, or removes the journal when everything was written), or a new repository (in a new, empty directory you have created, `prikk init`). Typed `manual`: `doctor` repairs nothing here. `verify` does not report it. |
| `PRIKK-DOCTOR-HELD-LOCK` | `info` | A lock file (`active.lock`, a ref lock, or a container lock) is held. One issue per held lock, naming its path, kind, recorded pid, and the liveness `prikk unlock` prints. Never blocks health on its own: a held lock is ordinary during a live write. The recommendation names `prikk unlock` for the full listing, and to clear one only after confirming its process is gone. |
| `PRIKK-DOCTOR-VERIFY-ERROR` | `error` | Repository verification failed before doctor could produce a report. |

Publication-trust issues also appear in doctor output as `error` diagnostics, with the trust code (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`,
`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`, `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`, `PRIKK-TRUST-POLICY-INVALID`, …) and message from
publication-trust verification; [Trust and Threat Model](trust-threat-model.md) says what each means. Records only closed branches reach are
`set-aside` (`PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE`), and received history signed by an unadopted key is `received-unadopted`
(`PRIKK-TRUST-RECEIVED-UNADOPTED`): both are information. Ref-publication diagnostics use their verification codes: a pointer lead
(`PRIKK-VERIFY-REF-POINTER-LEADS-LOG`), retained active cleanup (`PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`) and an unproved divergence
(`PRIKK-VERIFY-REF-DIVERGENCE`) are errors; candidate debris (`PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`) is a warning whose recommendation names
`prikk doctor --remove-ref-candidates`. The source also holds `PRIKK-VERIFY-SIGNATURE-MALFORMED`, `-DUPLICATE` and `-NONCANONICAL-ORDER` (a signature
envelope with a malformed algorithm, a repeated signature or signatures out of order; `warning`), but no verification reaches them: every format
this build opens refuses such an envelope at read, before they could be raised, so no repository prints them (the counter `signature
envelope warnings` stays at `0`).

`MissingForEmptyWal` and `ValidForNonEmptyWal` are healthy metadata states and produce no doctor issue by themselves.

## Doctor Repair Boundary

Doctor repairs are opt-in: a plain `prikk doctor` only diagnoses. The switches, all parsed in `crates/prikk-cli/src/args.rs`, are:

- `--repair-wal-tail`: truncates an incomplete final record from the default session's WAL and from each non-default active session's
  WAL.
- `--repair-tails [--plan-only]`: truncates the incomplete final bytes of every file that `prikk doctor --repair-tails --plan-only` lists,
  in one run: the WAL, the pointer index, the trust keys, the trust policy, the author keys, the received index, the three generation logs,
  the ref log, the trust chain, its witness, its anchor and the log of work taken back. It refuses interior damage in any of them, the
  same way with or without `--plan-only`.
- `--repair-index`: rebuilds the object index from the containers.
- `--repair-pointer-index-tail`: truncates an incomplete final pointer-index record.
- `--rebuild-pointer-index [--plan-only]`: re-derives the ref-pointer index from the ref log. Before switching away from the live slot, a
  real run saves the live slot, the rebuilt slot's earlier bytes, and the generation log's bytes before and after, to the recovery log as
  one run; `--recovery-restore <id>` undoes the whole switch byte for byte. A restore refuses, and writes nothing, if an ordinary write has
  landed in the rebuilt slot since (a new branch, a publication). The rebuild accepts a log that leads the pointer (the pointer at an
  earlier record of that ref's log, or absent). It refuses a pointer more than one transition ahead whose states all verify and chain back
  to the log, a completable lead, and a fork (a pointer that names a RefState the ref log does not hold, at a sequence the log already
  has). Any other lead is dropped and named. It restores a pointer entry only when the entry's RefState is one of that ref's log records.
  A refusal names the sound copy.
- `--rebuild-caches [--plan-only]`: rebuilds every derived cache that has a divergence check (the commit index from the worktree, the
  lifecycle-state cache by a full replay) and removes a damaged trusted-history cache.
- `--remove-stale-temps [--plan-only] [--force]`: removes the temporary files an atomic replace left, whose writer is judged gone;
  `--force` also removes those whose writer cannot be judged.
- `--remove-ref-candidates [--plan-only]`: removes every file in `.prikk/refs/tmp` (ref pointer candidates no command writes, and any stray
  file), clearing `PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`. It takes the active lock and the lock of each ref a decodable candidate names, in
  sorted order, and refuses at a running holder without waiting; reads again under the locks; saves each file's bytes in the recovery log
  (a `remove` entry), then removes it, then syncs the directory, so a crash leaves the file and a saved copy, and a second run finishes.
  `--plan-only` lists the files and writes nothing. A directory or other non-file in `refs/tmp` refuses before anything is touched: no prikk
  command removes it, because prikk never wrote it (`verify` fails the `refs` stage for it and says so). An empty directory is removed with
  no entry saved.
- `--unaccept-all [--plan-only]`: the way out of a log of work taken back (format 12) that is missing or damaged inside. It keeps the
  damaged file in the recovery log and replaces the log whole with one in which every held claim that names a patch no block holds is
  taken back, so nothing that was taken back returns by itself; accepted work you still wanted is no longer pending either, and an
  artifact that carries it brings it back. `--plan-only` lists the claims and patches and writes nothing. It refuses over a log that reads
  sound (`prikk sync unaccept` takes work back) and over an incomplete tail (`--repair-tails`). It is run alone, and `--recovery-restore`
  puts the kept file back.
- `--discard-damaged-commits [--plan-only]`: removes an acknowledged queued commit that the commit witness names and the WAL no longer holds
  soundly.
- `--restore-queue-target --ref <ref> [--not-current-branch] [--plan-only]`: gives an active queue back its owner when its ref metadata is
  missing or does not match.
- `--cancel-import <id> [--plan-only]`: cancels an interrupted `archive import`, saving the bytes it appended. It also removes the files the import wrote into the worktree that are unchanged since, keeps and names the ones you changed and the ones that were there before the import, puts the worktree's record back, clears the switch marker the import set, and removes the lifecycle-state cache. An import journal from 0.68.0 or before cannot say which files were there before, and the cancel says so. **A journal that does not read** (not empty; too short, a checksum that does not match, or not a journal; not one of a newer version, which is refused naming that prikk) is cancelled by its own id, the first 16 hex characters of the SHA-256 of its bytes: the cancel saves the journal's bytes to the recovery log, empties the journal, and **touches nothing else** (it cannot say what the import wrote, so it removes no object, unpublishes no ref and removes no file); `prikk verify` and `prikk doctor` then name what is left, and the same import runs again. `--plan-only` says the same and writes nothing. `--recovery-restore` of the saved entry is refused: the journal is not on the repair list, so an unreadable journal is never brought back.
- `--recovery-list`, `--recovery-restore <id> [--plan-only]` and `--recovery-clear [--plan-only]`: work with the recovery log.
  - A restore writes only files on its repair list: the WAL, the commit witness and `ref-name`; both slots of the ref pointer index, the ref
    log, the trust policy and the received index, and the generation logs of the pointer index, the trust policy and the received index;
    the trust keys, the author-key container, the trust chain, its witness, its anchor and the log of work taken back; the first slot of
    each object container and the object index; and the rename declarations and the worktree record (`worktree.baseline`), because
    [`prikk uncommit`](commands.md) rewrites them along with the queue.
  - A restore recognises the states its own interrupted writes leave, by their bytes, and finishes them: an append that stopped part-way
    (the file is longer than the repair left it and its extra bytes are a prefix of the removed ones) is completed, and a recreated file
    that is empty or holds a prefix of the removed bytes is written whole. It only extends a file whose bytes already equal the target's at
    the same offsets: no byte already there is changed or removed. A file in any other state is refused, and the plan says why.
  - A `remove` entry is recreated byte for byte where nothing is; any other file at the path is not overwritten.
- `--repair-main-ref`: recognized, performs no repair, and is always refused (``--repair-main-ref has no implemented repair; doctor cannot
  reconstruct a missing heads/main ref``).

`prikk ref complete <ref> [--plan-only]` is a separate command, not a doctor switch. It completes an interrupted publication that is a
completable pointer lead (`ref_completion.rs`).

Each repair that removes or overwrites bytes saves them to the recovery log, `.prikk/recovery/log` (see [Durability and Crash
Recovery](./durability-recovery.md)). `--repair-index` saves the ids it cannot re-derive, when any, the same way.

### `--repair-pointer-index-tail`

Truncates an incomplete trailing pointer-index record: a torn tail, by position (the last record ends past the file's length, and nothing
sound follows it). It mirrors `--repair-wal-tail` in shape and contract, including saving the removed bytes first, and holds the
pointer-index lock for its whole run. It refuses, unchanged, on a damaged entry, which truncation does not recover: `prikk doctor
--rebuild-pointer-index` re-derives the pointer index from the ref log, and it refuses while a pointer lead is still completable, so
`prikk ref complete <ref>` runs first.

### `--repair-index`

Rebuilds `containers/index.container` by scanning the object containers themselves. Use it when `verify` reports

```
error: integrity error: index entry for <id> resolves to an envelope with computed id <other>
```

which means an index entry points at a different record's bytes. The containers are self-describing (each record carries its own magic,
framed length and checksum), so everything needed to rebuild is still on disk, and a rebuild is a recovery rather than a reconstruction.

**A record that does not parse is not forgotten (0.71.0).** `verify` calls a frame that is all there and does not parse **damage when an index entry names it**, and the leftover of a stopped
write (a size that reached the disk before its data, which leaves zeros) when a whole index does not: it says so, exits `0`, and the record is not carried by `archive export`. The rebuild
keeps this true. An entry of the old index that names a record which now fails is written into the new index as it was, and the object it names is still reported as one the repair could not
re-derive. Where the old index cannot say what it named (missing, empty, cut, a damaged entry), the new one gets an entry for every such record, so `verify` says the same before and after the
repair, and a second repair changes nothing. **Not closed:** an index that lost whole entries at its end **and** a damaged record among the ones it named (two damages: the first leaves nothing
that marks it, so the second reads as a stopped write).

**A record an entry names is damage even when it reads as cut short (0.71.0).** A flipped length field makes a whole record look like a torn tail (its header claims more bytes than are there, or a later sound frame starts inside the range it claims). An index entry is a promise (it is appended after the record is durable), so where **an entry of the index names it** `verify` fails, before a repair and after one: the repair keeps that entry, and a second repair changes nothing. Where the index cannot say (missing, empty, cut, a damaged entry) a record that reads as cut short stays the leftover of a stopped write, so that a first write of a new repository stopped half way is not damage.

The repair reads and writes the index only; container bytes are never touched. It is idempotent: on a healthy repository it reports
`object index: nothing to repair (<n> entries)` and writes nothing. The new index is installed atomically (written to a temporary file,
synced, renamed over the old one), so an interruption leaves one whole index, never a mix.

Where the index names records that do not parse, the repair says so: `  damaged records still named: <n> (`prikk verify` keeps reporting them; no command repairs a damaged record in place)`. An id the old index named and the containers cannot give back is listed and saved to the recovery log on every run that reports it, and the command exits `1`; the index itself is rewritten only when its entries change.

**The repair holds the object-store lock for its whole run:** it is a writer to the index like any other. So:

- a writer (`commit`, `seal`, `tag create`, …) that arrives while a repair runs is refused with a `lock conflict`, and succeeds when retried
  after the repair finishes;
- a repair that arrives while a write runs is refused the same way;
- a stale `objects.lock`, left by a writer that died, refuses the repair with the message naming `prikk unlock`: the one case where you
  must act before the repair can run.

Taking the lock only around the final install would not be enough: the repair scans the containers first, and a writer appending between
the scan and the install would have its object dropped by an index rebuilt from the older state. The lock covers both. The object-store
lock also keeps two object-writing commands from producing this state (see [Concurrency and Locking](./concurrency-locking.md)); the
switch exists for a repository damaged before that lock existed ([Release Compatibility](release-compatibility.md)).

### Which repairs refuse what

`--repair-wal-tail` refuses while a repository-wide error exists, and skips an active session that has its own error. `--repair-tails`
refuses interior damage in any file it covers. `--rebuild-pointer-index` refuses ref-log damage and any completable lead. `--repair-index`
checks neither; it rebuilds the index from the containers under the object-store lock. Lock conflicts, stale locks and ref
compare-and-swap conflicts are in [Concurrency and Locking](./concurrency-locking.md).

### What doctor does not do

Doctor does not synthesize missing objects, repair a damaged ref-log record, repair checksum mismatches, repair signatures, trust a key,
reconstruct a trust policy, recover key material, or remove stored objects. A stale lock is cleared by `prikk unlock`, a person's
decision: no lock is stolen or expires on its own. An interrupted publication is completed by `prikk ref complete <ref>`; doctor itself
does not sign or append a ref state.

## Relationship to Rollback Verification

Repository `verify` counts active rollback-draft WAL records after classifying and decoding rollback-marked Patch payloads under the
supported replay subset. It also counts sealed rollback Blocks and sealed rollback Patch references.

`prikk rollback-draft-verify` is a stronger selected-ref pre-seal check for one active rollback draft. It verifies that the active WAL
contains exactly one rollback draft and that the draft payload matches the inverse Patch derived from the selected ref. See the [rollback
draft verification](../guide/rollback/rollback-draft.md#rollback-draft-verification) guide.

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Repository verification reports counters for objects, WAL records, Blocks, refs, ref logs, rollback material, publication trust, ref-publication issues, trailing partial WAL bytes, and active WAL metadata state. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`verification.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/output/verification.rs) |
| Verification checks object placement, envelope decoding, object identity, Block references, ref pointer/log consistency, WAL replay, rollback classification, and publication trust. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [data model](./data-model.md) |
| Publication trust checks Block, RefState, and RefUpdate envelopes against repository-local maintainer trust and reports issues separately. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [DC-11](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-11-MAINTAINER-TRUST-STORE.md), [trust and threat model](./trust-threat-model.md) |
| `verify` command failure occurs for active-WAL metadata integrity issues, publication-trust issues, or blocking ref-publication issues after printing the report. | [`main.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/main.rs), [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Active WAL metadata has six states, with two healthy states, two empty-WAL information states (`info`), and two non-empty-WAL integrity states. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Doctor is a diagnostic layer over verification with issue severities, issue codes, messages, recommendations, and an issue summary. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [`output.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/output.rs), [PR-011](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-011-DOCTOR-HANDOFF.md) |
| Doctor surfaces publication-trust and ref-publication issue codes in addition to doctor-owned diagnostics. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [`refs/verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/verify.rs) |
| Doctor mutation is opt-in and limited to the switches listed in the Doctor Repair Boundary; `--repair-main-ref` is recognized but performs no repair and is always refused. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [`args.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/args.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md), [durability and crash recovery](./durability-recovery.md) |
| Repository verification classifies rollback draft WAL records and sealed rollback material, while `rollback-draft-verify` performs a stronger selected-ref check. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`rollback/verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/rollback/verify.rs), [PR-029](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-029-ROLLBACK-DRAFT-VERIFY-HANDOFF.md), [PR-030](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-030-SEALED-ROLLBACK-HISTORY-HANDOFF.md), [rollback draft verification guide](../guide/rollback/rollback-draft.md#rollback-draft-verification) |
| Verify/doctor **text** output is current CLI vocabulary, not a stable machine-readable schema (`verify --format json` and `doctor --format json` are: `verify-report-v1`, `doctor-report-v1`). | [`output.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/output.rs), [DC-29](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-29-VERIFY-DOCTOR-INTEGRITY-RECOVERY-REFERENCE.md) |

## Provenance

This reference follows the DC-26 documentation-home model: current-state references live in the published mdBook, not under `rfcs/fdds/`. DC-38 documents
pointer-first publication diagnostics and the narrower doctor boundary; DC-39 added strict
new-envelope admission and, before RFC 103, format-1 signature diagnostics.

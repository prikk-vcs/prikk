# Changelog

All notable changes to prikk are recorded here. From 0.69.0 this file follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/): one heading per kind (`Security`, `Upgrading`, `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Output changes`), one short bullet per change, written for a user and linking to the page that explains it. Two kinds are this project's own promise to its consumers: **Upgrading** (what a user or a script must do) and **Output changes** (every changed sentence, before and after, for scripts that match on them). The reasoning and the measurements live in the pages and the RFCs, not here. Sections before 0.69.0 keep the older shape: they are what those releases published.

## Unreleased

### Upgrading

- **If you use `prikk-store` as a library:** `PatchAuthor.outcome` is a new `PatchAuthorOutcome` (it gains `unreadable`; it was `ChainSignatureOutcomeKind`), `PatchAuthor` gains `public_key`, and `AcceptReport.author_signature_outcomes` holds `AcceptedAuthorSignature` (the outcome and the public key) where it held `AuthorSignatureVerification`. The new types are `#[non_exhaustive]`.

### Added

- **`prikk trust author list [--format json]`** lists every author key id this repository has recorded, with its public key: recorded on first sight, bound to the id for this repository, conferring no authority. It reads only. `--format json` is `trust-author-list-v1`, one entry per id with `public_keys`. See [Commands](https://prikk.org/docs/reference/commands.html) and [JSON](https://prikk.org/docs/reference/json.html).
- **The public key beside the author key id**, to compare with `prikk key public --role author` on the author's machine: `show`, `status --format json`, `sync pending --format json` (`author.public_key`) and `sync accept --format json` (`author_signatures[].signature.public_key`), `null` where none is recorded or two are. See [JSON](https://prikk.org/docs/reference/json.html#the-author-key-a-patch-names).

### Changed

- **`prikk trust`'s summary** in `prikk help`: *Choose whose maintainer keys this repository trusts* → *Choose trusted maintainer keys; list author keys*.

### Fixed

- **With several AUTHOR signatures on one patch, an `invalid` author named the first one, not the one that failed** (`show`, `status --format json`, `sync pending`; 0.60.0 to 0.69.0). It names the one that failed.
- **A damaged author-key container was reported as an `invalid` author signature** (0.60.0 to 0.69.0), which reads as a forgery. The signature was never checked: the outcome is now `unreadable`.

- **`verify` and `doctor` sent a damaged author key, trust key or trust policy container to `doctor`, which printed the same line** (0.48.0 to 0.69.0): *… has a damaged entry; run doctor for diagnosis (nothing is repaired automatically)*. No command repairs a damaged entry in place, so the sentence now says so and names the ways out that were walked to `verify` exit `0` **with the branch and its files back**: a copy of this repository's own `.prikk/` taken before the damage; or, for the author key container, a new repository that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`) and then `prikk archive import <archive> --adopt` of an earlier archive; or, for the two trust containers, a new repository given the trust by `prikk trust import` of a `prikk trust export` file taken before the damage and then `prikk archive import <archive> --adopt` (an archive carries no trust record). **`--adopt` is what lands the branch:** a plain `archive import` puts the history beside it (`remotes/heads/main`) and leaves `heads/main` empty, and `--adopt` into a repository that trusts no maintainer leaves `verify` at `1`.

### Output changes

- **`show`'s author line:** *author <id> (sound)* → *author <id> (sound), key <64 hex digits>*; *(unverifiable)* → *(unverifiable), key not recorded here*; *(invalid)* with one key recorded → *(invalid), key <64 hex digits>*; with two different keys recorded for the id → *(invalid), two different keys are recorded for this id: compare each with `prikk key public --role author` on the author's machine (`prikk trust author list` shows both)*.
- **`author.outcome` is `unreadable`, where it was `invalid`,** in a repository whose author-key container has a damaged entry (`show`, `status --format json`, `sync pending`): *the author keys recorded here cannot be read (a damaged entry); restore this repository's `.prikk/` from a backup taken before the damage, or, in a new repository that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`), run `prikk archive import <archive> --adopt` on an earlier archive*. `sync accept` refuses there, as before.
- **`author.key_id` of an `invalid` author** with several AUTHOR signatures is the one that failed, where it was the first.
- **JSON, additive:** `author.public_key` in `show-report-v1`, `status-report-v1` and `sync-pending-v1`, and `author_signatures[].signature.public_key` in `sync-accept-v1` (always written; `null` per the table). The open set `author.outcome` gains `unreadable`.
- **`prikk trust author <anything but list>`:** a usage error (exit `2`) naming `list`; the `trust maintainer` usage lists `trust author list`.
- **`verify` and `doctor`, over a damaged author key, trust key or trust policy container:** *<container> has a damaged entry; run doctor for diagnosis (nothing is repaired automatically)* → *<container> has a damaged entry; no repair exists -- preserve the repository; the way out is …* (the ways above). The exit code (`1`) and the stage (`objects`) are unchanged.

## 0.69.0 — 2026-12-20

### Security

- **A retired key's point can be moved earlier** (`trust maintainer retire --key-id K --at <ref>=<block>` of a retired key, format 11), and the old *sound-copy* way out, which wrote the old tip's files again, is gone: branch from the point, close the stopped refs, `diff`, and commit only what you trust. **Affected:** 0.61.0 to 0.68.0, every release that has `trust maintainer retire` (built and run: `retire --key-id K` of a retired key, exit `1`, *a retired key is not retired again*; 0.54.0 to 0.60.0 have no `retire`). **What to do:** upgrade, `prikk format upgrade --to 11`, then `retire --at`. See [Security setup](https://prikk.org/docs/guide/security-setup.html) and [Trust threat model](https://prikk.org/docs/reference/trust-threat-model.html).
- **`add`, `rotate --to` and `trust apply` of a removed id whose public key another id holds adopted are refused** (`refusal-v1` `maintainer-key-bound-to-another-id`): the pair could be made again. **Affected:** 0.68.0 refuses adopting a second id for a held key, but not the add back of a removed id after a pair made earlier; 0.54.0 to 0.67.0 adopt a second id for a held key directly. Built and run on 0.54.0 to 0.68.0: `add` of the removed id, exit `0` on every one; `rotate --to` exit `0` on 0.61.0 to 0.68.0 (no `rotate` before 0.61.0). This build: exit `1`, store unchanged. See [JSON](https://prikk.org/docs/reference/json.html).

### Upgrading

- **Repository format 11, on demand:** `prikk format upgrade --to 11` moves a repository of 6 to 10 to 11 (a plain `format upgrade` stops at 10; `init` and `setup` make 10) and does not wait for key-signing findings. **A prikk older than 0.69.0 refuses a format-11 repository** (`unsupported format version: 11`). See [Release compatibility](https://prikk.org/docs/reference/release-compatibility.html).
- **What a script sees change:** `trust maintainer add`, `rotate --to`, `trust apply` of a removed id whose key another id holds: exit `0` → `1`; `retire --key-id K` of a retired key now names `--at` (exit `1` without it); a move is `trust statement move-earlier`. See [Commands](https://prikk.org/docs/reference/commands.html).
- **An import journal written by this prikk is version 3**; 0.68.0 and before cannot read it: finish or cancel an interrupted import with the prikk that began it. This prikk reads versions 1 and 2. See [Troubleshooting](https://prikk.org/docs/guide/backup-restore.html).
- **If you use `prikk-store` as a library:** two changes can stop code compiling, because neither type is `#[non_exhaustive]`: `RepositoryFormat` gains `V11` (an exhaustive `match` needs it) and `MergeEvidenceDisplay` gains `right_adopts_nothing`, `shared_patch_count`, `adopted_patch_ids`, `newest_common_blocks` and `bases_tried` (a struct literal or pattern needs them). Nothing is removed and no signature changes. The rest is additive on `#[non_exhaustive]` types: `TransitionAction::MovePointEarlier`, `FormatUpgradeOutcome::MarkerRestoredThenUpgraded`, `WayOut::TrustChainNewer`; new fields on `DeparturePlan` (`needs_format_11`, `others_after_the_point`), `MergeExecutionReport`, `CancelImportReport`, `ArchiveImportReport`, `HistoryTrustFinding`, `RecordedTransition` and `RestorePlanView`; new `FormatTarget`, `KeyStanding`, `RemovalDone`, `TransitionOutcome`, `InterruptedImport`, `CancelWorktreeReport`, `OthersAfterThePoint`, `key_standing`, `interrupted_import`, `remove_trusted_maintainer_planned`, `upgrade_repository_format_to`, `upgrade_repository_format_in_to`, `RepositoryFormat::admits_move_earlier` and `NOTHING_TO_ADOPT_ACTION`. The public API of the other library crates (`prikk-crypto`, `-error`, `-ffi`, `-hash`, `-object`, `-replay`) is unchanged.

### Changed

- **A criss-cross history merges, and a patch both branches hold is applied once.** Each newest common block is tried in id order and the first the merge is proven from is used and named; a repeat merge from a stale baseline now goes through instead of `pair_conflict`. See [Merge](https://prikk.org/docs/guide/merge.html).
- **`merge_baseline_block_id` records the block the proof started from** (the patches both sides hold since it are applied first, once); `verify` still checks only that it is a common ancestor. See [Data model lifecycle](https://prikk.org/docs/reference/data-model-lifecycle.html).

### Fixed

- **`archive import --adopt` of an archive whose repository holds a tag was refused as an *integrity error* and cut back, nothing kept** (0.66.0, 0.67.0, 0.68.0), where the same archive without `--adopt` imported. The history judgement of 0.66.0 asked for a branch's RefState chain and met the tag's. A tag is now judged as a tag: it is adopted as a local tag when its RefState and its Tag object are signed by an adopted key and the history of the block it names passes the judgement a branch's history does (the one `tag create --target <block id>` and `sync adopt-tag` apply); a tag that does not lands as a received pointer, as without `--adopt`, and the report names it with the reason. A damaged Tag object is refused before the first write, as every damaged object is. **Affected:** 0.66.0, 0.67.0 and 0.68.0 (built and run: exit 1, *RefState … is not a branch's*, branch and tag both cut back); 0.51.0 to 0.65.0 adopted the tag (and called it *a local branch*), 0.49.0 and 0.50.0 have no `archive export` to make the archive. This build: the branch and the tag adopted, `verify` and `doctor` 0. See [Backup and restore](https://prikk.org/docs/guide/backup-restore.html).
- **A closed standard output ended the command at the first write that found it closed, with the work half done and exit `0`.** `prikk sync seal heads/main --claims c.txt | head -1` sealed 2 or 3 of five claims, wrote one of six files, left `active.lock` held (`unlock` then named a running holder) and said nothing; `prikk setup . | head -c0` left no key files and no maintainer key adopted (*no maintainer keys adopted*), where an open run writes two seeds and adopts the maintainer key. A closed or failing standard output now stops the printing and nothing else: the command runs to its end, releases its locks, and leaves with its own exit code (a closed reader is still `0` with nothing on stderr); a standard output that *fails* (`/dev/full`) is finished the same way and then reported once, exit `1`, saying the operation completed and the printing failed. `log` and `cat` of a history of 1,500 blocks and a 200 MB file into `| head -1` cost the same as before (n=3). **Affected:** every release from 0.28.0 (checked in the source; built and run on each from 0.28.0 to 0.68.0, 43 releases): `sync seal` of five claims into a closed pipe sealed 3 of 6 blocks and wrote 1 of 6 files on each of 0.40.0 to 0.68.0 (the earliest that has `sync seal --claims`), and left a held lock file on each of 0.56.0 to 0.68.0; `setup` into a closed pipe left no key files and no maintainer key adopted on each of 0.34.0 to 0.68.0 (0.42.0 and 0.51.0 finished once in a first run and not in three more; from 0.34.0 to 0.39.0 the keys are not where this probe looked, and only the adoption was missing). This build: 6 of 6 blocks, 6 of 6 files, no lock, and a `setup` equal to an open run, three runs of each. **This is about standard output only:** a closed or failing standard **error** (`2>/dev/full`, or `2>&1 | head -c0`) still stops a command at the first diagnostic it cannot print, with exit `101` and its work not done, as in 0.68.0 (it is a ROADMAP row for 0.70.0). See [Commands](https://prikk.org/docs/reference/commands.html#exit-codes).
- **A cancelled import, or a resumed one that refused, left a branch's files in the worktree behind a branch it had cut** (0.67.0, 0.68.0): the cut now removes the unchanged files it wrote, keeps and names the rest, clears the switch marker and the lifecycle cache. See [Troubleshooting](https://prikk.org/docs/guide/troubleshooting.html).
- **`archive import --adopt` run again could not finish a branch left part-way published** (0.67.0, 0.68.0): the resume now takes a branch at a state of its own chain as its own and publishes the rest; a `doctor --cancel-import` beside a resume no longer lets the import go on over an emptied journal. See [Backup and restore](https://prikk.org/docs/guide/backup-restore.html).
- **`doctor --cancel-import` and a resumed import now remove the stale temporary file of a killed cache write under `.prikk`** (writer judged gone; a live or unjudgeable writer's is kept), instead of leaving `PRIKK-DOCTOR-STALE-TEMP-FILES`. See [Backup and restore](https://prikk.org/docs/guide/backup-restore.html).
- **`commands.md` said a patch id covers the patch before it:** it covers the operations, the purpose and the message (schema 2 and later); a new id comes from a node minted again or another message. See [Commands](https://prikk.org/docs/reference/commands.html).

### Output changes

- **Wrong or confusing sentences corrected:**
  - `uncommit` of a middle patch: *a patch id covers the patch before it* → *a change committed again gets a new patch id only where the patch is new*.
  - The refusal of a signer key id the repository has not adopted, the way out of a damaged trust chain and the sentence on an unreadable trust record said *run `prikk trust maintainer add` for it* / *`prikk trust maintainer add` and `remove`* with no arguments → each spells `--key-id <id> --public-key <hex>` (and `remove --key-id <id>`), as every other sentence of the kind did since 0.59.0.
  - A format-6 repository refusing a second signer's copy of an object: *`prikk format upgrade` moves it to format 8* → *to format 10* (the upgrade goes to the current format).
  - `trust maintainer list --help`: *format-9 or format-10* → *format 9 or later*; `trust maintainer retire --help` now says that `--at` of a key already retired moves its point earlier, never later, in a format-11 repository.
  - `extract`'s help shows `--ref` and `--claim` as optional (without both it extracts the current branch's tip).
  - `bundle import --adopt` with a maintainer key id that is not adopted: *precondition not met: precondition not met: …* → said once.
  - `tag create --target` and `branch create --from` of a patch id: *object type mismatch: expected block, got patch* and *… is a patch, not a block* → each also says what it takes (a block id `prikk log` lists, or a ref name).
  - The restore of a `--remove-ref-candidates` or `received remove` run ended *damage included* → it says the removed file or pointer is back.
  - The key-id mismatch refusal: *or remove the file* → *restore the key id file from your backup*, and it says removing it would make the key sign as `author` or `maintainer`.
  - The lost or damaged format marker's refusal (`verify`, `doctor`, every command that opens the repository): *`prikk format upgrade` … writes format 9, or 10 where the chain's anchor is there* → *writes format 9, format 10 where the chain's anchor is there, or format 11 where the chain holds a record that moves a retired key's point earlier* (the restore writes 11 there).
  See [Commands](https://prikk.org/docs/reference/commands.html).
- **Sentences that named a way out that did not work (words only; nothing a command writes or refuses changes):**
  - The way on after a retirement (*the block the point names: `prikk trust maintainer list` shows it*, in `verify`'s finding, `trust maintainer retire`'s result and refusals) → *the findings name it as `<ref>=<block>`, and `prikk trust maintainer list --format json` holds it, as `tip_block` under `point` of the key's `retire` or `move-earlier` entry in `chain`* (the text listing prints no block).
  - A tag kept as received because a local ref of its name exists (`archive import --adopt`): *a local branch tags/ta already exists … bring it in with `prikk merge --allow-no-audit --into tags/ta …`* (which refuses every `tags/` ref) → *a local tag tags/ta already names this block, so the tag is already here and there is nothing to adopt*, or *already exists and names another block, and a tag is not moved or replaced*, with `prikk diff --from tags/ta --to remotes/tags/ta`, `prikk log --ref remotes/tags/ta` and `prikk extract --ref remotes/tags/ta <new directory>`. A branch's sentence is unchanged.
  - An import again, refused while a file you changed is in the way: *restore or move aside any of these that you changed, then run `prikk branch switch <ref>` to finish it* (which refuses while the import's journal is there, naming the same import again) → *an archive import did not finish (id …); nothing was written, and `prikk branch switch` refuses while it is unfinished* and the three ways that work: put each changed file back and run the same import again (it resumes); `prikk doctor --cancel-import <id>` (keeps the changed file and names it); or move the changed files aside and run the same import again (it cuts the import back, exit `1`, nothing kept), then once more (it imports). `branch switch`'s own refusal and the *not cut back* refusal say *it resumes* only where it does.
  - A move-earlier record under a marker that reads 9 or 10 (*the trust chain is damaged (transition 3: it moves … point earlier, which only a format-11 repository's chain may hold)*) now says, before the sound-copy sequence, that the marker may be the damaged part: *move `.prikk/FORMAT` aside, do not delete it, and run `prikk format upgrade`, which verifies the repository and restores 11*.
  - The note an import prints about `verify` (*still exits 0* with a maintainer key adopted; *exits 1 while no maintainer key is adopted here* with none) is unchanged: measured true on `archive import` and `bundle import` in both states (a test pins each sentence to the exit `verify` then gives).
- **A standard output that fails (`/dev/full`)** still exits `1` with `error: failed printing to stdout: …`; the line now ends *; the command itself ran to its end, and what it does to the repository was done* (without *and what it does … was done* where the command's own exit code was not `0`). A closed reader (`| head -1`) is still exit `0` with nothing on stderr, and now the work is whole. A closed or failing standard **error** (`2>/dev/full`, `2>&1 | head -c0`) is not changed: exit `101`, as in 0.68.0.
- **`archive import --adopt` of a repository that holds a tag:** exit `1` (*integrity error … is not a branch's*, nothing kept) → exit `0`, with a `tags/<name>: adopted as a local tag` line (or *landed as `remotes/tags/<name>`* and the reason); `--format json` carries the tag in `landings`, beside the branches.
- **JSON closed sets gain `move-earlier`:** `trust-list-v1` `chain[].action` and `trust-apply-v1` `action` (a format-11 record that moves a retired key's point earlier). See [JSON](https://prikk.org/docs/reference/json.html).
- **`merge-base-ambiguous`** (exit `1`, `refusal-v1`, id unchanged) now means *several newest common blocks and the merge is proven from none (N tried)*; it names no block (it named each). A script matching it for *a criss-cross* now meets criss-crosses that merge.
- **`merge`, `merge-plan`, `merge-evidence`** print `baseline block: <b>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)` and `shared patches: N, held by both branches since the baseline: …`. JSON `merge-plan-v1` keeps its schema and its ids; `baseline_block_id` is the block the proof started from, and the two sentences are text lines only.
- **`merge-plan`, right side holds no patch the left lacks:** `action: review the evidence, then run 'prikk merge'` → `action: nothing to merge: the right side holds no patch the left lacks since the baseline, …` (JSON `action` id `review-then-merge` unchanged, its `action_message` is the new sentence); `merge` says `(<left> already holds the N patch(es) <right> has since it)`.
- **`trust maintainer remove`'s result line** is of one read of the trust set (no offered `add` that is then refused); a removal of an id that signed nothing says *nothing stops verifying: …* (it said *everything it signed stops verifying*). `prikk help trust` says *what it signed stops verifying …*.
- **`prikk setup` over an existing repository names the command that works for the key it finds** (not in the record → `add`; adopted here → *nothing to adopt*; under another id → sign as it; retired → make a new key). Sentences that said `trust maintainer add` with no arguments now spell `--key-id <id> --public-key <hex>`.
- **`doctor --cancel-import <id>`** now says what it did to the worktree (refs unpublished, files removed or kept, marker cleared, empty directories left, stale temporaries removed; `--plan-only`: *would be*), and its last line is *import cancelled* (it was *…; the repository is untouched*).
- **`doctor`'s line for an unfinished import** that published a branch says so (*it has published heads/main and written 3 file(s) into the worktree …*) and its way out says what the cancel does.
- **A resumed `archive import` that refuses** after publishing cuts the branch and its files and says so, or, where you changed a file, does not cut (*the import was not cut back, and it is still unfinished*, exit `1`); `--adopt` again of a part-way branch: *not adopted …* → *adopted as a local branch*; an import beside a running cancel: exit `1`, *the import journal changed while this import was starting …*.

## 0.68.0 — 2026-12-15

### Security

- **`archive import` checked the file, then read it again to write, and wrote what the second read found.** A file that changed between the two (a share another program writes, a restore running beside it, or a swap on purpose) was written from the bytes the check never saw: the import said *adopted as a local branch* over a store `verify` then failed, or stopped half way and left an unfinished import for `doctor` to name. Now every read of the file after the check is tied to the section the check matched: the bytes are hashed as they are read and compared with the manifest's checksum, and a record read by seeking with the checksum its own record carried. A change is refused, naming the section (*the archive changed while it was being imported: its blob container is not what the check read … nothing was kept of this import*), exit `1` (`refused` in `--format json`, as for every `archive import` input it refuses without an id of its own), and the import **cuts itself back before it exits**: the repository as it was, no unfinished import, the next command working, nothing typed. The cut saves the bytes it removes to the recovery log first, as `doctor --cancel-import` does; a kill during the cut leaves the unfinished import as before (`doctor` names it; the same import again or `--cancel-import` ends it; after a kill inside the cut itself, `verify` exits `1`, and the first retry exits `1` with an integrity error and finishes the cut, so it is the next one that imports). One limit: when a **retried** import refuses after an earlier run had published the branch, the cut removes that branch and its files stay in the worktree (the same import of the honest file again adopts it; `doctor --cancel-import` run instead of the retry leaves the same). **Affected:** every release with `archive import`, 0.51.0 through 0.67.0, measured on each (0.51.0 to 0.53.0 built from their tags, 0.54.0 to 0.67.0 the published binaries; external review 084's `hand-archive-swap.sh`, one bit flipped in a blob container of the archive, the import frozen after each of its reads of the file in turn, the changed file copied over it, resumed): *adopted as a local branch* over a store `verify` then fails, after 37 of 67 stops on 0.51.0, 53 of 96 on 0.52.0 to 0.55.0, and 123 of 166 on 0.56.0 to 0.67.0. The whole probe on 0.66.0 and 0.67.0 (a flip in each kind of section; six archives, 996 stops): on each, 123 of the 166 stops with the change in a blob container ended `adopted as a local branch` and `verify` exit `1`; 211 stops left an unfinished import (100, 40, 52, 7 and 12 of the 166 for the ref log, block, ref-state and patch containers and a flip in the middle of the file); 334 of the 996 left a store that was neither the one before nor the honest import's. This build: 0 of 714 stops (119 reads of the file each; the check no longer reads each section twice) adopted a branch `verify` then fails, 0 left an unfinished import, 0 left the store changed (the emptied `import/journal` and the recovery log's saved copy of the cut bytes aside). **Not changed:** `bundle import` has its own re-check and does not cut back (20 of its 66 stops leave objects written, the same retry finishing them; unchanged from 0.67.0). **No advisory. Action: upgrade;** run `prikk verify` on a repository that imported an archive from a file that could change while it was read.

- **`archive import --adopt` republished a ref log's `RefUpdate` with any number of signatures.** The limit of four counted signatures per object (a MAINTAINER signature by an adopted key does not count) held for every object an import writes, but not for the `RefUpdate`s of the ref log an archive carries and `--adopt` republishes as a local branch's history. An archive whose `RefUpdate` carried five counted signatures was imported with all of them (measured on every release from 0.57.0 to 0.67.0: five stored, `verify` exit `0`; 0.51.0 to 0.56.0 do not read the test archive, which declares repository format 8, and were not measured), where an object with five is refused. It is now refused whole, before the first write, with the same sentence (*… would carry at least 5 counted signatures, above the limit of 4 per object …*), and nothing is stored. A counted signature is by definition not an adopted key's, so none of them was trusted; the limit is what bounds the verifications a later `verify` pays per object. A store that already holds such a `RefUpdate` is not changed.

- **One public key could be adopted under two key ids, and retiring one id left the key signing under the other.** `trust maintainer add --key-id <a second id> --public-key <the key>` was accepted for a key an id held already, so was `trust maintainer rotate --from <id> --to <a new id> --public-key <the same key>` and a `trust apply` of a statement that did the same, and so was `add` of a retired or a removed key's public key under a new id. A retirement ends an id, not a key: after `retire K` the holder of the key sealed on as the second id, `verify` exit `0` (measured on 0.67.0, format 10, with ordinary commands: all five commands were accepted: the key under a second id, a rotation to its own key, a retired key under a new id, a removed key under a new id, and a statement; and in the cases that retire the first id the key then sealed under the second with `verify` exit `0`). A public key is now **adopted under one key id, ever**: each of those is refused before anything is written, naming the id that holds the key and the way out for its state: *adopted* (the key signs as that id; a rotation to its own key needs a new key), *retired* (a retired key is not adopted again: a new key from `prikk key generate --out <path> --role maintainer`, or on Windows `prikk key generate`, adopted under its own id), *removed* (add it back as the id that held it: what that id signed verifies again); for `trust apply` the sentence says a new statement is needed, and what it must say. Adding a removed id back with its own key is still allowed, **unless another id holds that key retired** (a repository that holds one key under two ids already): then `add`, `rotate` and `trust apply` refuse that too, a rotation does not hand the key it retires to a removed id that holds it, and `remove` does not offer to add such an id back. An `add` of an id that is adopted already does nothing, as before. The `refusal-v1` id is **`maintainer-key-bound-to-another-id`** ([JSON reference](docs/src/reference/json.md)). **Affected:** every release measured, 0.51.0 through 0.67.0 (0.51.0 to 0.53.0 built from their tags): `trust maintainer add` of a key under a second id exited `0` on each, and after the first id was removed (0.51.0 to 0.60.0, which have no `retire`) or retired (0.61.0 to 0.67.0) the key sealed as the second id with `verify` exit `0`. A repository where one public key is adopted under two ids (`trust maintainer list` shows two rows with the same 64 hex digits, and now says so in a `note:` on each and in `keys[].also_adopted_as`). Such a repository is not changed and not refused, and `verify` reads it as before. `retire`, `rotate --from` and `remove` (and each one's `--plan-only`) now say the key stays adopted as the other id and the command that stops it, `remove` says what stops (what was signed under the removed id) and not *everything it signed*, and `prikk doctor` warns `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED` for the harmful state: an id retired or removed whose key is still adopted as another, so the retirement or removal did not stop the key (measured on 0.67.0-made pairs with the published binary: each of those ends was reachable, and the key kept sealing as the other id). Two ids that are both adopted get no `doctor` line.

### Upgrading

- **No repository-format step**, no new command and no new JSON schema. One flag becomes optional (`--baseline-block`), `trust-list-v1` gains `keys[].also_adopted_as`, two `refusal-v1` ids are new (`maintainer-key-bound-to-another-id`, `merge-base-ambiguous`) and one is retired (`signature-created-at-not-zero`).
- **Three things a script saw as exit `0` are exit `1` now.** `trust maintainer add`, `rotate` and `trust apply` of a public key that an id holds already (adopted, retired or removed) are refused: a public key is adopted under one key id, ever. So is taking a removed id back, by any of the three, when its key is retired under another id (see *Security*). `trust maintainer remove` and `remove --plan-only` of a key that was retired are refused, where they said *maintainer key was not trusted* and did nothing. `remove` of a key that is not adopted, on a format 8 repository whose key container is damaged, is refused, where it exited `0` over the damage. A script that wants to know whether a key is already adopted reads `trust maintainer list --format json`.
- **A delivery 0.67.0 refused for a signature with a `created_at` that is not `0` is accepted now**, and stored as `0`. A 0.67.0 binary still refuses such a repository's archives and bundles (`signature-created-at-not-zero`); upgrade it, or restore the archive with this release into a fresh directory and give the peer what that repository makes ([release compatibility](docs/src/reference/release-compatibility.md)).
- **`merge`, `merge-plan` and `merge-evidence` run without `--baseline-block`.** A script that passed it sees no change in what they print. A script that took their exit `2` for *no baseline given* now gets a merge, or a plan, or evidence, or a refusal naming the blocks.
- **A repository that already holds one public key under two ids is not changed**, and `verify` reads it as before. `trust maintainer list` marks it, and `prikk doctor` warns (`PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED`) where retiring or removing one id did not stop the key.
- **If you use `prikk-store` as a library, this release breaks it once.** `prepare_merge_evidence`, `prepare_merge_plan`, `execute_merge` and `execute_merge_under_lock` take the baseline as `Option<ObjectId>` (`None`: find it). `plan_departure` returns `Planned` (`Plan(DeparturePlan)`, or `NothingToPlan { why }` for a removal of a key that was removed or never adopted) where it returned the plan or a `Precondition` error. `remove_trusted_maintainer` returns `Removal` (`Removed`, or `NothingToDo { why }`; `Removal::removed()` is the old `bool`). `MergeEvidenceDisplay`, which is not `#[non_exhaustive]`, gains the field `baseline_computed`, so a struct literal of it no longer compiles. `Planned`, `Removal` and `NewKeyRole` are new enums and not `#[non_exhaustive]`. The other additions (`KeyStillAdopted` and the functions beside it, and the new fields of `DeparturePlan`, `RecordedTransition`, `TrustChainView` and `MergeExecutionReport`, which are `#[non_exhaustive]`) only grow it. `prikk-crypto`, `prikk-error`, `prikk-ffi`, `prikk-hash`, `prikk-object` and `prikk-replay` have no change in their public API.

### Output changes

- **`archive import` of a file that changes after the check** (including `--adopt`): exit `0` (*adopted as a local branch*, `verify` then exit `1`) or exit `1` with an unfinished import named by `doctor` → exit `1`, *the archive changed while it was being imported: its <section> is not what the check read (…); nothing was kept of this import*, the repository as it was, no unfinished import.
- **`trust maintainer add`, `rotate` and `trust apply` for a public key an id holds already** (adopted, retired or removed): exit `0` (`--format json`: `trust-add-v1` with `"newly_added": false`, `trust-apply-v1` with `"applied": true`) → exit `1`, `refusal-v1` id `maintainer-key-bound-to-another-id` (in `--format json` of `add` and `apply`; `rotate` has no JSON form), nothing written. That includes **the removed id that holds the key itself, where the key is retired under another id** (`add`, `rotate --to` it, or a statement for either), and a rotation that would hand the key it retires to such an id (*with <id>'s own public key*). **`seal` for a retired id, or under a second id for an adopted key**: exit `1` as before, with new words.
- **`trust maintainer list` marks a key adopted as more than one id**: a `note: this public key is also adopted as <id>` under each row, and `keys[].also_adopted_as` in `trust-list-v1` (always present, the other ids, `[]` when none; rows and order unchanged; absent before). **`retire`, `rotate --from`, `remove`, and their `--plan-only`**, acting on an id whose key is also adopted as another, print `note: the key of <id> is also adopted as <other>: …` and `to stop it: …`; exit codes and refusals are unchanged. **`remove`'s result line** for such a key reads *what was signed under <id> stops verifying* (or *nothing stops verifying*, as the plan says), where it read *everything it signed stops verifying*. **Where the id's key is retired under another id**, `remove`'s line ends *…, and it is not added back: its key was retired as <id>* where it offered `trust maintainer add` to restore it, the line *… add it back and `prikk trust maintainer retire` it* is not printed, `remove --plan-only` adds *<id> would not be added back: …*, and a different key under that removed id is no longer told that re-adopting with the original key works. **`prikk doctor`** adds the warning `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED` (exit unchanged).
- **`trust maintainer retire` of the last adopted key**: *… Adopt the key that takes its place first (`prikk trust maintainer add`), or hand its place over in one step with `prikk trust maintainer rotate --from <id> --to <id> --public-key <hex>`* → *… The key that takes its place is a new one: `prikk key generate --out <path> --role maintainer` makes a new key and prints its id and public key. Adopt it first (`prikk trust maintainer add --key-id <its id> …`) …*; exit `1` and no id as before. **`trust maintainer add` of a retired id**: *… a retired key is never adopted again; adopt its successor under a new id* → *… never adopted again, under this id or any other. `prikk key generate --out <path> --role maintainer` makes a new key …*; exit `1`, `refusal-v1` id `refused`, as before. **`trust maintainer add` of an id another key holds**: the sentence no longer offers `PRIKK_MAINTAINER_KEY_ID` as a way to sign under a distinct id and names `--role maintainer` in the key route; exit `1`, id `maintainer-key-id-adopted-with-different-key`, as before.
- **`bundle import` and `archive import`'s forged-signature refusal no longer offers `PRIKK_MAINTAINER_KEY_ID`** as a way for the sending maintainer to sign under a distinct id: the same seed under another id is refused in the sender's own repository, where its key is adopted under the old id. The way on is a key made by `prikk key generate --out <path> --role maintainer` (on Windows, `prikk key generate`). Exit `1` and the id `forged-publication-signature` are as before.
- **On Windows, `key generate` without `--out` and the messages that name a new key** say `prikk key generate` and where to save what it prints, not `--out` and *mode 0600*; the missing-seed refusal names the two files to save (`Create one with `prikk key generate` (save the seed it prints as <seed>, and its key id as <seed>.key-id)`). Unix words are unchanged.
- **`archive verify` over an archive with more signatures than verdicts** (an object signed by two keys, a CI or AUDIT signature, two AUTHOR signatures, a `RefUpdate` with more than one counted signature): `signatures.checked` and `signatures.not_checked_count` rise to the number of signatures (a `RefUpdate` with four extra signatures: *checked 3, not checked 0* → *checked 3, not checked 4*, in `--format json` `not_checked_count` 4 and four entries in `not_checked[]`); the MAINTAINER line reads *not checked: MAINTAINER key <id> is not carried by this archive* where it read *signed by a key this archive does not carry*; exit codes are unchanged.
- **A delivery whose signature carries a `created_at` that is not `0`** (`bundle verify`, `preview` and `import`, `archive verify` and `import`, `sync accept`): exit `1` → `0`, and the stored signature carries `0`. One refusal id is retired: `signature-created-at-not-zero` is printed by no command ([JSON reference](docs/src/reference/json.md)).
- **`merge`, `merge-plan` and `merge-evidence` without `--baseline-block`**: exit `2` (*requires --baseline-block*) → they run and print `baseline block: <id>, the newest block both branches reach`. **With the flag given the output is byte for byte what it was** (text and JSON of the three, and of `merge`, measured). Their usage lines read `[--baseline-block ID]`.
- **Without `--baseline-block`, for two branches that share more than one newest block**: exit `1`, `refusal-v1` id `merge-base-ambiguous` (`merge-plan --format json` prints it; `merge` and `merge-evidence` have no JSON form), naming each block. **For two branches that share no block**: exit `1`, *precondition not met: <left> (target Block …) and <right> (target Block …) share no Block, so no baseline Block is an ancestor of both*; with a baseline given, the sentence is as it was (*baseline Block … is not an ancestor of target Block …*). Nothing is written by either.
- **A second merge of a branch that went on after the first**: `pair_conflict` (*merge refused: <branch> is not confluent with <branch> from baseline …*, exit `1`) with the fork's baseline, which was what the flag took → merged, exit `0`, with nothing named: the baseline found is the tip the first merge took in.
- **`merge-plan --format json`'s `baseline_block_id`** holds the baseline used: the block given or, with the flag left out, the one found. The text's `baseline block:` line says which.
- **The received-ref refusal and the *not adopted* reason name `prikk merge --allow-no-audit --into <branch> --from <received>`** (before: `--baseline-block <block>` and a sentence on where to find the block).
- **`trust export` beside a trust change on a format 6, 7 or 8 repository**: exit `1` (*integrity error: the trust record read from the containers does not derive to this repository's trust tip*) → exit `0`, a file of the state it read.
- **`trust maintainer remove --key-id K --plan-only` for a key that was removed or never adopted**: *maintainer key was not trusted: K* → *nothing to plan: K is not adopted any more (it was removed)* / *… K is not an adopted key*; exit `0` as before. A key that left while the plan ran: exit `1` (*cannot remove K: K is not adopted any more*) → the same `nothing to plan` sentence, exit `0`.
- **`trust maintainer remove --key-id K` for a key that was removed or never adopted**: *maintainer key was not trusted: K* → *nothing to do: K is not adopted any more (it was removed)* / *nothing to do: K is not an adopted key*; exit `0` as before.
- **`trust maintainer remove --key-id K` and `remove --plan-only` for a key that was retired**: exit `0`, *maintainer key was not trusted: K* for both (measured on 0.67.0, format 10) → exit `1`, *cannot remove K: K was retired by transition N; what it signed before its point still counts, and `remove` cannot change a retired key*, the same sentence for both, nothing written. The refusal has no `refusal-v1` id (`remove` has no JSON form); `trust apply` of a statement for it is `statement-action-invalid`, as before.
- **`trust maintainer remove --key-id K` for a key that is not adopted, on a format 8 repository whose key container is damaged**: *maintainer key was not trusted: K*, exit `0` (`verify` exit `1`) → *integrity error: trust key container has a damaged entry; no repair exists -- …*, exit `1`. `remove --plan-only` is unchanged (that sentence, exit `1`).
- **An error about a path that is not a regular file names the path**: `integrity error: read target is not a regular file` (and *stat target*, *mutation target*) → `integrity error: <path>: read target is not a regular file`.
- **An i/o error from an atomic write or the cache's append names the file**: `error: i/o error: Permission denied (os error 13)` → `error: i/o error: <path>: Permission denied (os error 13)`.
- **The history-judgement note**: `note: judging the whole history this write builds on (<cause>); this takes about 2 seconds for each 10,000 blocks` → `…; the time grows with the number of blocks and with the number of key retirements`.

### Changed — a merge finds its own base: `--baseline-block` is optional

- **`--baseline-block` is optional for `merge`, `merge-plan` and `merge-evidence`.** Left out, prikk uses the newest block both branches reach and says which (`baseline block: <id>, the newest block both branches reach`). It refuses, before anything is written, in two cases: the branches share no block (a precondition, as a given baseline that is no ancestor of a branch always was), and they share more than one newest block, which is a criss-cross history (two merges of the same lines, each way): the refusal names each block, says either is accepted, and names `prikk merge-plan --baseline-block <block> …` to compare them and `--baseline-block <block>` to choose (`refusal-v1` id `merge-base-ambiguous`). Given, the flag works as it always did. It was never a security property: `verify` and `doctor` check that a merge block's recorded baseline is a common ancestor of both parents, which the one found is, and the merge block records the baseline used, as before. **Merging a branch in again needs nothing named**: the newest block both branches reach is the tip already merged in, where the older baseline gave `pair_conflict`. One function finds the base, for the three commands and for `bundle preview` (which keeps its own behaviour). The pages that said what `verify` checks now say a common ancestor, not the true or the newest one. `merge-plan --format json`'s `baseline_block_id` holds the baseline used, given or found; no field is new. stikk reads `merge-plan` as text and passes `--baseline-block` always, so it is not affected.

### Changed — the merge a refusal names runs as printed

- **The sentences that name the merge that takes a received branch in** (the received-ref refusal, and the *not adopted* reason of an adopting import over an existing local branch) **name a command that runs as printed**: `prikk merge --allow-no-audit --into <branch> --from <received>`, with no `<block>` to fill in and no pointer to the branch's log.

### Changed — a received signature's `created_at` is written as `0`, and no delivery is refused because of it

- **0.67.0 refused a received signature whose `created_at` was not `0`** (a field no signature covers). That also refused a repository's own archive when the repository held one: a repository that took one in through 0.66.0 or older (an exchange artifact accepted by `sync accept` is enough) could not restore from its own backup. Now `bundle import`, `archive import` (the objects and the ref log the archive carries) and `sync accept` write `0` there, and `bundle verify`, `bundle preview` and `archive verify` say nothing of it. A repository that already holds one restores from its own archive on this release, whether 0.66.0, 0.67.0 or this release made the archive. It does not rewrite what is stored, and no stored signature becomes two: the stored value and the carried one are one signature.
- **A 0.67.0 binary still refuses such a repository's archives, and its bundles of a branch that reaches it** (`signature-created-at-not-zero`), and the 0.67.0 *Upgrading* note about it stands for that binary.

### Changed — four sentences named a route that no longer works, and now name the new-key route

- **`prikk key generate --out <path> --role maintainer`, or on Windows `prikk key generate`.** `retire`'s last-key refusal (*Adopt the key that takes its place first*), `add`'s retired-id refusal (*adopt its successor under a new id*), `seal`'s *is not trusted by policy; run `prikk trust maintainer add` for it* when the id was retired or the signer's key is adopted as another id (it says to sign as that id), and the refusal of `add` for an id another key holds, which no longer offers the same seed under another `PRIKK_MAINTAINER_KEY_ID` as a way to sign under a distinct id (a key made by `key generate` has one). For an id never adopted, `seal`'s advice is unchanged.

### Changed — `archive verify` counts every signature, once

- **`signatures.checked` and `signatures.not_checked_count` (and the text line *signatures checked: N, not checked: M*) counted verdicts, not signatures:** one per object (and per `RefUpdate` of the ref log) for its MAINTAINER signatures together, one for its AUTHOR signatures together. A MAINTAINER signature by a key the archive does not carry, beside one by a key it does, was neither checked nor named (*checked 10, not checked 0* over an object whose second signer had been removed), only the first AUTHOR signature without material was named, and CI and AUDIT signatures were looked at by nothing, so *not checked: 0* did not say that every signature had been checked. Now every signature on every object and every `RefUpdate` has one outcome: **checked** (its key is carried and it verifies), **unresolvable** (its key is carried and it does not verify: damage, as before, one line each), or **not checked**, one line per signature naming the object, the key (or the role, for CI and AUDIT) and why. `checked`, `not_checked_count` and the length of `unresolvable` add up to every signature the archive carries, and `not_checked_count` is the length of `not_checked`. What is damage is unchanged, a signature that is not checked never makes an archive inconsistent, and `archive import` does not read these counts. `signatures.note` says where each signature's outcome is named (`prikk verify`, after import). The JSON field names are unchanged ([JSON reference](docs/src/reference/json.md), [archive format](docs/src/reference/archive-format.md)).

### Fixed — `prikk key generate`'s own next steps, and every message that names a new key, named `--out`, which refuses on Windows

- **`key generate` without `--out` printed *recommended: re-run with --out <path>* and *mode 0600*, and on Windows `--out` refuses** (a seed file there would be written at inherited permissions), so the tool's own advice was refused. So were the missing-seed refusal (*Create one with `prikk key generate --out <path>`*), `setup`'s two messages, the two author-key-id refusals and the author-only clause. **One function now names the route for the platform the message is printed on, and this release's new messages (the trust refusals, `retire`'s last-key refusal, `doctor`'s recommendation, the forged-signature refusal) ask it too:** Unix is unchanged (`prikk key generate --out <path> --role maintainer`, or `author`); Windows is `prikk key generate`, whose next steps say to save the seed and its key-id file in the key directory (`%APPDATA%\prikk`), or elsewhere with `PRIKK_MAINTAINER_SEED_FILE` (`PRIKK_AUTHOR_SEED_FILE`) pointed at the seed, and to save a second maintainer key elsewhere so the current seed is not overwritten. `--out` still refuses on Windows.

### Fixed — `trust export` of a sound repository was refused as damaged when a trust change landed beside it

- **It read the policy, the keys and the chain, then the keys and the policy again to build the file, and a change between the reads gave a file of two states,** refused as *the trust record read from the containers does not derive to this repository's trust tip; nothing is exported* (nothing written, the next run right). **Affected:** a repository of a format with no trust chain (6, 7 or 8; measured on 0.67.0, format 8: 21 of 49 frozen reads around each change, with the external architect's `probe57`, which reads each file the command reads); format 10 was not (0 of 177 frozen reads). It takes no lock and derives the file from one read; a record that disagrees with itself is the same on every read, and keeps its error. This build: 0 of 66 frozen reads on format 8, 0 of 129 on format 10.

### Fixed — a departure plan whose key left while it ran gave two sentences and two exit codes for one condition

- **`trust maintainer remove --key-id K --plan-only` of a key that was not adopted when the plan started said *maintainer key was not trusted* and exited `0`; of one that was removed while it ran, it was refused** (*cannot remove K: K is not adopted any more (it was removed)*, exit `1`). Measured on 0.67.0 with a `remove` and an `add` of the key in a loop beside 1,500 plans: 476 said the first, 195 the second. It reads the trust set once now, and the one condition is one sentence, `nothing to plan: K is not adopted any more (it was removed)` (or *K is not an adopted key*), and exit `0`, as `remove` of such a key is (1,500 plans: 553 of it, none refused). `retire --plan-only` of it stays a refusal (exit `1`), as `retire` is.

### Fixed — a write to a file under `.prikk/cache` that the system refused named no file

- **`doctor --rebuild-caches` and `commit` over a cache directory the user could not write said `i/o error: Permission denied (os error 13)`.** They say `i/o error: <whole path>: Permission denied (os error 13)` now, the form a created file's failure already had. This is every atomic write (`commit`, `seal`, `verify`'s record, `init`, `format upgrade`) and the cache's append; other failures on files prikk writes are listed in the report and keep their words for now.

### Fixed — `trust maintainer remove` of a key that was retired said it was not trusted and did nothing

- **The key was trusted, and what it signed before its retirement still counts, so the sentence was false and `remove` had not done what it asks** (that the key's signatures never count). `remove` and `remove --plan-only` of a retired key are refused now, exit `1`, in one sentence that says so (*cannot remove K: K was retired by transition N; what it signed before its point still counts, and `remove` cannot change a retired key*), and nothing changes. `remove` of a key that was removed or never adopted, whose signatures never count already, does nothing and exits `0` as before, and says how it left (`nothing to do: K is not adopted any more (it was removed)` / `… K is not an adopted key`).

### Fixed — `trust maintainer remove` of a key that is not adopted exited `0` over a damaged key container

- **On a repository with no trust chain (format 8; formats 6 and 7 read the same way), `remove --key-id K` for a key that is not adopted said *maintainer key was not trusted: K* and exited `0`** while one entry of the trust key container was damaged and `verify` exited `1`: a success reported over damage. It refuses now, as its `--plan-only` already did, exit `1`: *integrity error: trust key container has a damaged entry; no repair exists -- …*. Format 9 and 10 read the chain, not that container, and refused a damaged chain already. Measured on 0.67.0: one byte flipped in `trust/keys.container` of a format 8 repository, and in `trust/transitions.container` of a format 9 and a format 10 repository.

### Fixed — a path that was not a regular file where prikk reads or writes one named no path

- **`commit` with a directory at `.prikk/cache/commit-index.v2` gave `integrity error: read target is not a regular file`** and named nothing. The six places that make this error (the reads, the stat of a file's state and of its identity, the range read, and the open for a write) name the whole path in the form `<path>: <error>` now: `integrity error: <path>/.prikk/cache/commit-index.v2: read target is not a regular file`.

### Fixed — the note a write prints before it judges the whole history gave a rate the binary cannot keep

- **It said the judgement takes *about 2 seconds for each 10,000 blocks*.** The cost grows with the blocks **and** with the number of key retirements (20,000 blocks and 20 retirements: 2.7 s; about 30 evenly spread retirements: past the stated rate). It says what the time grows with and gives no figure.

## 0.67.0 — 2026-12-12

### Security

- **A received object could carry a value in a field no one signed, and the store kept it.** A signature's `created_at` is outside what the signature covers, and every prikk writes `0` there (checked at every release tag). A bundle or archive could carry any other value, change nothing a signature or an object id checks, and be imported and kept as received. Now every path that admits received objects refuses a signature whose `created_at` is not `0`, before it writes anything: `bundle verify`, `bundle preview`, `bundle import`, `archive verify` and `archive import` (over its objects **and over the ref log it carries**, whose `RefUpdate` records are signed envelopes too) and `sync accept`; exit `0` → `1`, *<type> <id> carries a signature by <key id> with created_at <n>: that field is not signed, so a received signature must carry 0 there (nothing was written)*, `refusal-v1` id `signature-created-at-not-zero`. **Affected:** 0.20.0, the first release with `bundle import`, through 0.66.0. Measured with that one value set to `7`: `bundle import` admitted it on 0.20.0 and 0.51.0 (built from their tags) and on every published release from 0.54.0 to 0.66.0; `archive verify` and `archive import` on 0.51.0 and 0.54.0 to 0.66.0, over an object and over the ref log; `sync accept` on 0.23.0 (built from its tag, its first release) and 0.66.0. The releases between are read from the source: no admitting path judged the field. On 0.66.0, `archive import --adopt` of an archive with `7` in a `RefUpdate` signature exited `0`, adopted the branch and kept the `7` in the receiver's ref log. Objects already stored are not judged again. **No advisory. Action: upgrade.** A repository that received such an object from an older prikk still holds it, and cannot make an archive or a bundle that 0.67.0 accepts (see *Upgrading*; [release compatibility](docs/src/reference/release-compatibility.md)).
- **`archive verify` did not check the signatures on the ref log an archive carries, and said `not checked: 0`.** The check covered the seven object sections and passed over the ref log, whose `RefUpdate` records are signed. With one bit flipped in one of those signatures and every checksum recomputed, `archive verify` exited `0` (*internally consistent*, `not checked: 0`) and `archive import --adopt` exited `0`, landing the branch as `remotes/heads/main` and saying it was not adopted. Now each `RefUpdate` the ref log carries goes through the same check as an object's signature: one by a carried key that does not verify makes the archive inconsistent (`archive verify` exit `1`, naming the record) and `archive import` refuses before its first write; one by a key the archive does not carry is named *not checked*, as before for objects. `signatures.checked` counts them too: one more for each ref update the archive carries. **Affected:** 0.51.0, the first release with `archive`, through 0.66.0 (measured on 0.51.0, built from its tag, and on every published release from 0.54.0 to 0.66.0; the two between are read from the source). **Trust held:** `--adopt` checks each `RefUpdate` before it publishes one, so no forged record became a local branch; what failed was the backup check, which passed an archive whose branch would not come back as a local branch. **No advisory. Action: upgrade, then run `prikk archive verify` again on the archives you rely on.** Honest archives made by 0.54.0, 0.57.0 and 0.66.0 verify and import as before, with a larger count.

### Upgrading

- **No repository-format step**, and no new command, flag or JSON schema. If you use `prikk-store` as a library, its public API only grows.
- **A command that does not write now reads a closed current branch** (exit `1` → `0`). A script that took the refusal for *the branch is closed* reads `prikk status` (`current branch: heads/main (closed)`) or `closed` in `branch list --all --format json`.
- **`tag create --target heads/<name>` refuses where `branch create --from heads/<name>` does**, where a key that no longer counts moved the branch.
- **A received object with a non-zero `created_at` is refused** (every prikk writes `0`), and **an archive whose ref log holds a signature that does not verify** is refused. Run `prikk archive verify` again on the archives you rely on.
- **A repository that already holds a received signature with a `created_at` that is not `0` cannot make an archive or a bundle 0.67.0 accepts.** A repository that took one in through 0.66.0 or older (an exchange artifact accepted by `sync accept` is enough) still holds it. 0.67.0 does not judge what is already stored, so `verify`, `doctor` and `archive export` exit `0` on it; but `archive verify` of the archive it makes, `archive import` of that archive, and `bundle verify` and `bundle import` of a bundle of a branch that reaches the object, exit `1` with `signature-created-at-not-zero`, and asking again gives the same file. Nothing in 0.67.0 finds the object or changes it. A 0.66.0 binary still verifies and restores such an archive. Upgrade before you accept the next delivery ([release compatibility](docs/src/reference/release-compatibility.md)).
- **A script that matched `refused` for a malformed key id or public key, or for files in the way of an adopting import**, now sees the case's own id (see *Output changes*).
- **`doctor --rebuild-caches` exits `1` when what is at the trusted-history cache's path is not a file prikk can read**, and removes nothing.

### Output changes

- **A command that reads the trust set beside a trust change** (`verify`, `doctor`, `log`, `tag create`, `sync adopt-tag`, `trust maintainer list`, `check` and `export`; format 9 and 10): exit `1` with `PRIKK-TRUST-CHAIN-BROKEN`, *the trust chain is damaged (the chain holds N record(s) and its witness … records N+1: the chain file was lost or cut)*, or `damaged-repository` in `--format json` → what the command answers alone. Measured on the published 0.66.0, format 10, 300 `trust maintainer add` and `remove` beside two loops of each command: `trust maintainer list` said it in 50 of 909 runs, `verify` 42 of 478, `doctor` 28 of 435, `log --ref heads/main` 49 of 929; this build, 0 in each, on format 10 and on format 8. A chain that is cut is reported in the same words, byte for byte.
- **`trust maintainer list` beside a trust change** shows its keys and its chain from one state. On the published 0.66.0 the adopted keys could be those before the change and the chain the one after it, in 21 of its 158 reads (in text and in `--format json`).
- **`doctor`, a damaged trusted-history cache** (`PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED`): the recommendation *nothing is required; a record damaged inside keeps this note until the file is removed, and removing .prikk/cache/trusted-history.v1 is safe: …* → *nothing is required; `prikk doctor --rebuild-caches` removes the file (`prikk doctor --rebuild-caches --plan-only` lists it first), and the next write judges the history once and keeps it again*. In `--format json`, its `repair` `null` → `{"action": "command", "argv": ["doctor", "--rebuild-caches"], "plan_first": true}`.
- **`doctor --rebuild-caches` over a damaged trusted-history cache:** a new line, *trusted-history cache: damaged; removed: the next write judges the history once and keeps it again* (`--plan-only`: *would be removed*), and the file is removed; 0.66.0 left it and said nothing of it. Its help line adds *removes a damaged trusted-history cache (the next write judges once)*.
- **A directory (or a symbolic link) at `.prikk/cache/trusted-history.v1`:** `doctor`'s message *the trusted-history cache (…) is damaged: …* → *the trusted-history cache's path (…) holds a directory, not the file prikk keeps there: …; while it is there, no write keeps what it judged* (and the same for *a symbolic link*), with a recommendation that names no command (`repair` `null` on both). `doctor --rebuild-caches` and its `--plan-only`: exit `0` → `1`, *precondition not met: .prikk/cache/trusted-history.v1 is a directory, not the file prikk keeps there, and prikk does not remove what it did not write: move it out of the way, then run this again; nothing was written*.
- **A trusted-history cache prikk cannot read** (the file, or `.prikk/cache`, not readable to it): `doctor`'s message *the trusted-history cache (…) is damaged: …* → *the trusted-history cache's path (…) could not be inspected (<why>): prikk does not know what is there, so `prikk doctor --rebuild-caches` refuses it and removes nothing; …*, with the recommendation to make it readable, then run `prikk doctor --rebuild-caches`. `doctor --rebuild-caches` and its `--plan-only`: an unreadable file, exit `0` (nothing said of it) → `1`; an unreadable `.prikk/cache`, exit `1`, *i/o error: Permission denied (os error 13)* → `1`; both now *precondition not met: .prikk/cache/trusted-history.v1 could not be inspected (<why>), and prikk does not remove what it cannot tell is its own: make .prikk/cache and the file in it readable to prikk, then run this again; nothing was removed or written*. The entry is kept.
- **`tag create --target heads/<name>` where a key that no longer counts moved the branch:** exit `0` (the tag was created) → exit `1`, *cannot create tags/<t>: the history of heads/<name> holds records this repository does not trust (…)*, the words `branch create --from heads/<name>` already gave. Over a distrusted block the refusal now names the branch, *the history of heads/<name>*, where 0.66.0 said *the history of block <id>*; `--target <block id>` is unchanged.
- **The history refusal on a repository with no trust chain (format 8 and older)** (`seal`, `merge`, `branch create`, `tag create` and the other writers that judge history): the first way out *if the key was removed by mistake, or its holder simply left, add it back (`prikk trust maintainer add`) and `prikk trust maintainer retire` it, …* → *this repository has no trust chain (its format is older than 9), and `prikk trust maintainer retire` records a transition in one, so it needs `prikk format upgrade` first: … add it back (`prikk trust maintainer add`), run `prikk format upgrade` (it refuses while `prikk verify` does not pass, so the key comes back first), then `prikk trust maintainer retire` it, …*. Format 9 and 10 are unchanged.
- **The history refusal over a key that signed past its retirement point** (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`; the writers' refusal, `branch reopen`'s, and the reason `bundle import --adopt` and `archive import --adopt` give for keeping a branch under `remotes/`): *… (N finding(s); the first, PRIKK-TRUST-SIGNED-AFTER-RETIREMENT: … the sound-copy sequence from the point: (1) … (4) …). Ways out: a retirement is not undone, … start a new branch from <block> …* → *… (N finding(s)). Ways out: a retirement is not undone, … start a new branch from <block> …. The first finding, PRIKK-TRUST-SIGNED-AFTER-RETIREMENT: …*: the same words, the way out that works in place first. Other findings' refusals are unchanged.
- **A command that does not write to the branch, over a closed current branch, with no `--ref`** (`log`, `worktree-status`, `tree`, `cat`, `diff`, `extract`, every `checkout` mode, `inverse-plan`, `rollback-preview`, `rollback-draft-verify`, `bundle preview`, `bundle preview --adopt`): exit `1`, *precondition not met: .prikk/current-branch names heads/<name>, which is closed; run `prikk branch switch heads/<name>` …; `--ref` given explicitly still works meanwhile* (where the command has `--format json`, `refusal-v1` id `refused`; `cat` and `extract` said `damaged-repository`) → exactly what the command answers with `--ref heads/<name>`, byte for byte, exit code included (`diff`, which takes no `--ref`, answers as on an open branch). **`branch create heads/<new>` without `--from`** the same → what `--from heads/<name>` answers (exit `0`, the branch created); **`doctor --rebuild-caches`** and its `--plan-only` the same → exit `0`, the caches rebuilt (or planned) against heads/<name>. `commit`, `seal` and `rollback-draft --append-inverse` are unchanged.
- **`trust maintainer list` over a closed current branch** (format 9 and 10): the line *for a statement: --trust-tip <hash> (a statement cannot be made here: .prikk/current-branch names heads/<name>, which is closed; run `prikk branch switch …`)* → *for a statement: --trust-tip <hash> --in-history <the branch's tip>*, as on an open branch; in `--format json`, `for_a_statement.in_history` `null` → the tip. A statement made from it applies, and `verify` passes.
- **`doctor`'s `PRIKK-DOCTOR-CURRENT-BRANCH` and `verify`'s warning, over a closed current branch:** the recommendation *run `prikk branch switch heads/<name>` to a branch that exists and is open; where none is, `prikk branch create heads/<new> --from heads/<name>` makes one to switch to; `--ref` given explicitly still works meanwhile* → *every command reads heads/<name>, and `commit`, `seal` and `rollback-draft --append-inverse` refuse to write to it: to write, run `prikk branch switch heads/<name>` to an open branch (`prikk branch list` shows them), or `prikk branch reopen heads/<name>` to open it again*. `verify`'s line *warning: current-branch pointer could not be resolved: precondition not met: .prikk/current-branch names heads/<name>, which is closed; …* → *warning: the current branch heads/<name> is closed: …*. `doctor`'s headline, in text and in the JSON `message`: *precondition not met: .prikk/current-branch names heads/<name>, which is closed* → *the current branch heads/<name> is closed* (the code `PRIKK-DOCTOR-CURRENT-BRANCH` is kept). Exit codes unchanged; `verify`'s JSON unchanged.
- **`merge` into a branch that already holds a merge, from the same baseline** (`merge-evidence` and `merge-plan` the same): exit `1`, *merge refused: heads/<from> is not confluent with heads/<into> from baseline <id> (outcome: EvidenceFailure, reason: malformed_required_evidence)* (or *Deferred, reason: sequence_internal_dependency_deferred* where each side creates a file and then edits it) → exit `0`, the merge sealed, where the sides are confluent. `merge-evidence`'s *left operations* / *right operations* count each patch once (a side that held a merge counted the merged-in patches twice). `merge-plan --format json`: `status` `blocked-evidence-failure` → `confluent-subset`, `outcome` `evidence-failure` → `confluent`, `reason` `malformed_required_evidence` → `proven_confluent` (`blocked-deferred`, `deferred` and `sequence_internal_dependency_deferred` in the second case).
- **Refusal ids** (`--format json`): `trust maintainer add` with a malformed key id or public key: `refused` → `maintainer-key-id-malformed` / `maintainer-public-key-malformed`; `bundle import --adopt` and `archive import --adopt` with a file in the way: `refused` → `worktree-files-in-the-way`, words unchanged.
- **A malformed key id or public key:** *invalid signature: signature key_id must contain only …* → *precondition not met: --key-id `<id>` is not a key id: …* (from the environment: *PRIKK_MAINTAINER_KEY_ID holds `<id>`, which is not a key id: …*); *malformed persisted data: maintainer public key must be …* → *precondition not met: --public-key `<key>` is not a public key: …* (`trust maintainer add` and `rotate`). Exit codes unchanged.
- **A received signature with a non-zero `created_at`** (`bundle verify`, `preview` and `import`, `archive verify` and `import`, `sync accept`): exit `0` → `1`, `refusal-v1` id `signature-created-at-not-zero`.
- **`archive verify`:** `signatures checked` (`signatures.checked`) also counts the ref log, one more for each ref update; with a ref-log signature that does not verify, `archive verify` and `archive import` exit `0` → `1`; in `--format json`, `archive verify`'s `ok` `true` → `false` and `signatures.unresolvable` names the ref update, and `archive import` prints a `refusal-v1` document (id `refused`) where it printed `prepo-import-report-v1`.
- **Incomplete-tail refusals** (exit `1`, unchanged): the trust key, trust policy, author key and received-index containers: *back it up, truncate it to the named offset, then run `prikk verify`* → *run `prikk doctor --repair-tails`, then retry*; the pointer index (`seal`, `branch create`): *run `prikk doctor --repair-pointer-index-tail`, then retry* → the same *`--repair-tails`* sentence; a cut trust policy: *run `prikk trust maintainer add` …, then `prikk doctor --repair-tails` drops the partial bytes* → *run `prikk doctor --repair-tails`, which drops the partial bytes, then `prikk trust maintainer add` …*.
- **The refusal of a received ref** now lists `tree`, `cat`, `diff` and `extract` among its readers, and it and the *not adopted* reason name the whole `merge` command, or an adopting import where the branch does not exist (see the entry below).
- **`init` of a path that does not exist:** *i/o error: No such file or directory (os error 2)* → *<path> does not exist (nothing was written); create it and run `prikk init` again, or run `prikk setup <path>`, …* (`refusal-v1` id `io-failure`, unchanged).
- **`commit --ref heads/<name>` where the branch does not exist:** the refusal adds *heads/<name> does not exist; run `prikk branch create heads/<name>` first, …*.
- **`worktree-status` behind a branch that deleted files:** *(0 file(s) it added since this worktree was last written from it are not here yet; not a deletion)* → *(since this worktree was last written from it, heads/<name> deleted N file(s) that are still here: …)*.
- **Lines and clauses that are gone:** `commit`'s *note: … remain later increments*, `seal`'s *note: audit plugins remain later PRs*, `status`'s *status: … not yet implemented* line, and the *remain later …* clause of the notes of `checkout --patch-plan`, `inverse-plan`, `rollback-preview` and `rollback-draft`.
- **Reworded:** `bundle preview`'s rename note (JSON `rename_note`); *this session has no commit witness* for *the classification of a session written before 0.49.0 applies* (`verify`, `doctor`); *is a block*, *is a ref-state* (`uncommit`, `show`); *the inverse of a RenamePath is not built* (`inverse-plan`); `archive import`'s note on what `verify` does; `doctor --remove-stale-temps --force`'s line for a temporary removed on `--force` alone; `doctor`'s lock, seal-cleanup and left-behind-bytes sentences.

### Fixed — a sound trust chain was called damaged when a trust change ran beside a reader

- **A trust change appends to the chain, then its witness, then its anchor, and a reader takes no lock.** A reader that read the chain before the change and the witness after it found the witness a record ahead, and called the chain cut, naming the sound-copy sequence. Now a chain defect is reported only when two reads in a row agree on it, with at most three reads. A damaged chain is still reported, one read later. **Affected:** format 9 and 10 repositories, 0.61.0 through 0.66.0.

### Changed — `doctor --rebuild-caches` removes a damaged trusted-history cache

- **A record damaged inside the cache kept `doctor`'s note through every later write**, and the note's way out was to delete the file by hand. Now `prikk doctor --rebuild-caches` removes it, under the lock `commit` takes, and the next write judges the history once and keeps it again. Something at that path that prikk did not write is refused, never removed, and so is an entry prikk could not inspect (its kind, or the file, could not be read): a command that removes something must know what it is.

### Changed — `tag create --target heads/<name>` judges the branch's states, as `branch create --from` does

- **A name is judged by the states that put it there; a block id by the block.** Where a key that was then removed moved `heads/x` to a block a key that counts signed, `branch create --from heads/x` refused and `tag create --target heads/x` created the tag: it judged the block alone, and took the removed key's word for where `heads/x` points. Now it judges the branch's states, their log records and every block they reach, and refuses as `branch create` does. `--target <block id>` judges the block, as before, and `sync adopt-tag` judges the received tag's block. The library's `create_local_tag` still judges the block; `create_local_tag_from` takes what is built on.

### Changed — the history refusal's first way out is one that works where it is given

- **On format 8 and older** the first way out named `prikk trust maintainer retire`, which refuses there (a retirement is recorded in the trust chain, and the repository has none), and its own refusal named `prikk format upgrade`, which refuses while `verify` does not pass. Now the refusal says so, in the order that works: add the key back, `prikk format upgrade`, retire the key, run the command again (walked to `verify` `0`).
- **Over a key that signed past its retirement point** the first finding's words, which end in the four-step sequence that moves the sound history to a new repository, came before the way out that works in place. The way out comes first now, in the writers' refusal, in `branch reopen`'s and in an adopting import's reason.
- **Two releases on one repository** ([release compatibility](docs/src/reference/release-compatibility.md)): after a close over records only closed branches reach, 0.66.0's `verify` exits `0` and sets them aside; 0.65.0's exits `1`. The page says what each prints.

### Changed — the documentation site is published when a release is tagged

- **The site describes the latest release.** It was published on every push to `main` that changed the documentation, so for a time it described a binary nobody had; it is now published when a release is tagged, and `main`'s pages are in the repository under `docs/`.

### Changed — the documentation describes the binary it ships with

- **Release history lives in this file.** A page says what the binary it ships with does; when a release changed or added something is
  here, in each JSON field's *since* ([JSON output](docs/src/reference/json.md)), and in
  [Release Compatibility](docs/src/reference/release-compatibility.md), which also holds what an older release left that the current
  binary meets. Every message a page quotes was checked against the binary's text, the guide pages' examples were run, and every
  fact corrected was run first; a page promises nothing the ROADMAP does not schedule.
- **Pages that were wrong say what the binary does.** Among them: [Backup and Restore](docs/src/guide/backup-restore.md)'s first step
  failed (it named seed files it never wrote) and now starts from `prikk setup`; several pages said new repositories are format 8 or 9
  (they are 10); pages said text edits and mode changes could not be inverted or rolled back, and that a history with renames could not be
  replayed, all of which the binary does.
- **[Troubleshooting](docs/src/guide/troubleshooting.md) is organised by message:** each way out is under the sentence the binary prints.

### Fixed — a departure plan could read two trust states

- **`trust maintainer remove --plan-only` and `retire --plan-only` take no lock**, and checked the key in one derivation of the trust set, then judged under a policy loaded from a second. A trust change between the two made a plan of two states: the key it was about checked as adopted, the objects judged under a policy without it (*stops nothing verifying*, where alone it said what it stops). Now the plan builds its policy from its one derivation, as `trust maintainer list` does. A plan alone prints what it printed. **Affected:** 0.61.0 through 0.66.0. Measured on the published 0.66.0 by freezing the plan at each of its reads while a trust change ran: format 10, the plan printed *removing <key> stops nothing verifying* at 42 frozen states (21 for each trust change); format 8, at 16 of 520; this build, at none on either. 0.61.0 to 0.65.0 are read from the source.

### Fixed — a command that does not write to the branch refused a closed current branch

- **Reading a closed branch was refused only when it was the default.** `log`, `tree`, `cat`, `checkout --patch-plan` and the other readers answered with `--ref heads/main` and refused without it, because they shared the writers' resolution of the current branch. Now a command that does not write to the branch answers without `--ref` exactly what it answers with `--ref` naming the current branch. `bundle preview --adopt` now says what `bundle import --adopt` does there (exit `0`; the history is kept under `remotes/`). So do `branch create` without `--from` and `doctor --rebuild-caches`, which write a new branch and derived caches, not to the closed one; the second is the command the damaged-cache note names, so it now works there too. `doctor` and `verify` say what a closed current branch does now. The writers refuse as before, and what `merge`, `sync seal` and the adopting imports default to is unchanged. **Affected:** every published release measured, 0.60.0 through 0.66.0.

### Fixed — a second merge into a branch was refused as malformed evidence

- **A merge block carries the merged-in patches under their own ids**, so a side whose history holds a merge reached each of them twice: at the block that sealed it, and at the merge block. The proof counted both, read the second creation of each file as malformed, and refused a sound second merge (`b1` into `b0`, then `b2` into `b0` from the same baseline) while `verify` passed. Now each patch is counted once, at the block that sealed it, in the evidence and in what a merge adopts. Nothing stored changes; a side whose blocks carry each patch once is judged and adopted exactly as before. **Affected:** every published release measured, 0.60.0 through 0.66.0 (the external architect's `hand-merge2.sh`).

### Fixed — `trust maintainer remove` and `retire` took time that grew with the square of the refs

- `remove`, `remove --plan-only` and `retire --plan-only` read the ref log once for each ref, and `retire` read each ref's tip from a new view of the object index. At 4,000 tags: `remove` **7.18 s → 0.72 s**, `retire --plan-only` **15.52 s → 0.77 s**. Their output is unchanged.

### Changed — refusals and notes say what the binary does, and their ways out work when followed

- **The ways out were followed to the end.** Each incomplete-tail refusal (trust keys, trust policy, author keys, the received index, the pointer index) names *run `prikk doctor --repair-tails`, then retry* where it named a manual truncate or a second repair; the cut trust policy names the repair, then `trust maintainer add` with the key's original public key. The received-ref refusal lists the commands that read a received ref and names the way into a local branch that exists there (`merge --into`, or an adopting import). `commit --ref heads/<absent>` names `branch create`, the switch and the commit, in the order that works, and where a first commit with no history belongs (`prikk setup <new-dir>`). Each was walked to a passing `verify`.
- **Statements that were wrong:** `init` of a path that does not exist names it and both ways in (`mkdir`, or `prikk setup <path>`); *no command removes them yet* and *until reclamation exists* → *no command removes them*; `doctor`'s *a active lock* → *a lock of kind active*; the seal-cleanup way out says *with the maintainer key that seals here* for *signer-backed*; `doctor --help`'s `--repair-tails` line no longer lists ten of its thirteen files (`--plan-only` names each one); `verify`'s *the classification of a session written before 0.49.0 applies* → *this session has no commit witness*; a malformed key id or public key names the argument or variable it came from (`--key-id`, `--to`, `--public-key`, `PRIKK_<ROLE>_KEY_ID`) where it said *invalid signature* or *malformed persisted data*; `worktree-status` behind a branch that deleted files counts and names them as deletions.
- **Lines that only promised are gone:** `commit`'s *… remain later increments*, every `seal`'s *note: audit plugins remain later PRs* and `status`'s *… plugins not yet implemented*. The plan and rollback notes say what they do, without *remain later PRs*; *inverse planning for RenamePath awaits a rename authoring path* → *the inverse of a RenamePath is not built* (and the same for CreateSymlink); `checkout --patch-plan`'s refusal *does not yet support* → *does not support*; on Windows, `key generate --out` says it *does not write a seed to a file on Windows*; `bundle preview`'s rename note says a moved path shows as a delete plus a create, without *until rename authoring lands* (also its JSON `rename_note`).
- **Smaller corrections:** `uncommit <block id>` and `show <ref-state id>` say *is a block*, *is a ref-state*; `archive import`'s note says what `verify` does, as `bundle import`'s does (exit `1` while no maintainer key is adopted, else exit `0` with the history reported as not verified); `doctor --remove-stale-temps --force` says *by --force; its writer could not be judged: …* for a temporary it removed on `--force` alone, where it said *its writer is gone*.

### Changed — the help and refusals no longer cite our record numbers

- Twelve strings ended or held a bare *(RFC 165 R4)*, *(RFC 166 D5)*, *(RFC 168)* and the like: seven help lines (`config list`, `ref complete`, and the `doctor` lines `--rebuild-pointer-index`, `--discard-damaged-commits`, `--restore-queue-target`, `--recovery-list`, `--cancel-import`), two `verify` verdict messages (`commit-witness-integrity`, `commit-witness-substituted-earlier-record`), `doctor`'s substituted-record finding, `diff`'s symlink refusal and the ref-candidate way out. The numbers are gone and the rest of each line is as it was; no id, exit code or JSON key changes.

### Changed — the merge a refusal names is the whole command, and four sentences say what is so

- **The merge advice is the whole command.** The refusal of a received ref (`checkout --patch-plan --ref remotes/heads/main`, and every command that does not take one) and the *not adopted* reason of `bundle import --adopt` and `archive import --adopt` named `prikk merge --from`, which exits `2` as written: `merge` also needs `--allow-no-audit` and `--baseline-block`. **Before:** *… and taken into a local branch by `prikk merge --from`* / *bring it in with `prikk merge --from remotes/heads/main`*. **After:** *… taken into heads/main by `prikk merge --allow-no-audit --baseline-block <block> --into heads/main --from remotes/heads/main`*, with *`<block>` is the newest block that both … reach: the one their histories share or, after an earlier merge of the received branch, the tip that merge took in; `prikk log --ref <branch> --format json` lists each block's `parent_block_ids`*. Where the local branch does not exist, the refusal names `bundle import --adopt` or `archive import --adopt` instead. Walked on a first merge and a second one, and from a bundle and an archive.
- **`branch create` over a surviving ref log** said *resuming it is not yet supported (see DC-61)*. It names the repair, `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`, which gives the branch its pointer back, and walked: `verify` is clean afterwards.
- **Three more sentences:** `doctor`'s *the bytes stay until a command that reclaims them exists* → *the bytes stay, and no command removes them*; the patch-set digest's refusal of a received ref no longer says *yet*, *a later stage* or cites design records; a lifecycle cache of another `parent_policy` says *the only policy this version reads*, not *merge deferred to DC-13*.

### Changed — four refusals have their own `refusal-v1` id

- `signature-created-at-not-zero`: a received signature with a non-zero `created_at` (see *Security*).
- `maintainer-key-id-malformed` and `maintainer-public-key-malformed`: `trust maintainer add --format json` with a malformed key id or public key printed `refused` (`rotate` has no JSON form; its refusal carries the same id, typed).
- `worktree-files-in-the-way`: a file in the way of the current branch's files. `bundle import --adopt` and `archive import --adopt` printed `refused`; `branch create`, `merge --into` and `sync seal` refuse in the same words and have no JSON form. The words are unchanged.
- Each is recorded in [JSON output](docs/src/reference/json.md) with its *since*. No existing id is renamed.

## 0.66.0 — 2026-12-10

### Security

- **`bundle import --adopt` and `archive import --adopt` made a local branch over history holding a record no trusted key signed**, where the delivered branch's own states were signed by an adopted key. **Affected:** `archive import` 0.51.0 through 0.65.0 (0.54.0 and later measured on the published binaries, 0.51.0 to 0.53.0 on builds of their tags), `bundle import` 0.57.0 through 0.65.0 (measured on each). The sender needs a key you have adopted. `verify` reports it (exit `1`). **No advisory. Action: upgrade, and run `prikk verify`;** if it names a publication trust issue on a branch you adopted, do not build on that branch. See *Changed — breaking once: nothing is built on history the repository no longer trusts* below.
- **`bundle preview` of a received bundle could take time that grows with the square of the history.** **Time only:** the command writes nothing. At 10,000 blocks, a bundle that shares nothing with yours: **10.1 s → 0.23 s**; a branch diverged from one you hold: **31 s → 1.3 s**. **Affected:** the bundle that shares nothing, 0.58.0 through 0.65.0 (measured on each published release; 0.54.0 to 0.57.0 are not slow); the diverged branch, measured on 0.54.0 and 0.65.0, and in the code since 0.37.0 (read, not run before 0.54.0). **No advisory. Action: upgrade.** See *Fixed — `bundle preview` took time that grew with the square of the history* below.

### Upgrading

- **Writers refuse history the repository no longer trusts.** A repository that removed a maintainer key without retiring it, and kept working, will meet this on its next `seal`: add the key back with its original public key, then `trust maintainer retire` it, which keeps what it signed.
- **`bundle import --adopt` and `archive import --adopt` keep such a branch under `remotes/`** instead of making it a local branch. Read `adopted` in the report, not only the exit code, which is `0` either way.
- **`verify` and `doctor` exit `0` when the only distrusted records are ones that closed branches alone reach.** A script that gates on a removed key's records must also read `closed_branch_set_aside[]`.
- **`commit` and `rollback-draft --append-inverse` refuse over a damaged trust chain.** Restore a sound copy, as `seal`'s sentence says.
- **A non-null `current_branch` no longer means a branch you may write to:** it names a closed current branch too. Read `closed` in `branch list --all --format json`.
- **The first write after upgrading, and the first after any change of trusted keys, judges the whole history** (about 2 seconds for each 10,000 blocks) and says so in one line on standard error. What it judged is cached in `.prikk/cache/trusted-history.v1`. The file is derived: **no repository-format change**, and deleting it costs one more judgement.
- **`cat` and `tree` no longer fail, or warn, for damage in a file they do not need.** `verify` is the check for damage.
- **If you use `prikk-store` as a library:** nothing is removed or renamed. `create_local_tag`, `sync seal` and merge execution now refuse distrusted history themselves, the adopting imports keep it under `remotes/`, and the append of a queued patch refuses over a damaged chain. If you compose your own seal or branch creation, call `ensure_may_build_on` first.

### Output changes

Every `--format json` value below was measured on the published 0.65.0 and on this build. A command with no `--format json` form has no refusal id before or after.

- **`seal`, `sync seal`, `merge`, `branch create`, `tag create` and `sync adopt-tag` over distrusted history:** exit `0` → `1`, *precondition not met: cannot <command>: the history of <what> holds records this repository does not trust (N finding(s); the first, PRIKK-TRUST-…). Ways out: …*. The refusal's id is `history-not-trusted`, **typed and not printed**: none of these has a `--format json` form.
- **`bundle preview --adopt`, `bundle import --adopt` and `archive import --adopt` of a branch with such history** (`--format json`; exit `0` both): `adopted` `true` → `false`, `landed_as` `heads/<name>` → `remotes/heads/<name>`, and the reason (`import_adoption.reason` in the preview, `remote_reason` in the reports) `null` → *its history holds records this repository does not trust (…)*.
- **`verify`, records only closed branches reach:** exit `1` → `0`. In `verify-report-v1` they leave `publication_trust_issues[]` for the new array `closed_branch_set_aside[]` (always present), code `PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE`. In text: `records set aside on closed branches: N`, then one `set-aside [CODE]: …` line each.
- **`doctor`, the same repository:** exit `1` → `0`, `healthy` `false` → `true`; the issues go from `PRIKK-TRUST-PUBLICATION-UNTRUSTED` (`error`) to `PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE` (`info`).
- **`doctor`, a damaged cache file:** a new `info` issue, `PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED`. It stops nothing.
- **A writer that judges the whole history** now prints, on standard error, *note: judging the whole history this write builds on (…); this takes about 2 seconds for each 10,000 blocks*.
- **`commit` and `rollback-draft --append-inverse` over a damaged trust chain:** exit `0` → `1`, *integrity error: the trust chain is damaged (…)*, the sentence `seal` already refuses with. A damaged policy or key container alone, a repository with no adopted key and a torn tail still queue.
- **A closed current branch is named.** `status`, and `log` and `worktree-status` given `--ref`: the line *current branch: <unresolved; run `prikk doctor`>* → *current branch: heads/main (closed)*, and `current_branch` `null` → `"heads/main"`. `branch list --all`: that row's `current` `false` → `true`, beside `closed: true`, and the text line is starred. Without `--ref`, `log` and `worktree-status` refuse there as before. `null` and the *unresolved* line now mean one thing: the pointer names a branch that does not exist, or cannot be read. A writer given the closed branch refuses with the closed-branch sentence, as a plain `commit` does (`seal` with nothing queued says there is nothing to seal); `branch-closed` is that refusal's id, which no writer prints.
- **Two messages beside a closed current branch:** `branch switch heads/<missing>` said *… and the current branch cannot be resolved* → *… and the current branch heads/main is closed*; `doctor --restore-queue-target` with no witness said *prikk cannot resolve your current branch* → *your current branch heads/main is closed*. Exit codes and flags are unchanged.
- **A `.prikk` that is a regular file, a FIFO or anything else that is neither a directory nor a link** is refused in words: *precondition not met: .prikk is not a directory (it is a regular file); prikk keeps a repository in a directory named .prikk: move the file out of the way to use prikk here*. Before: *i/o error: Not a directory (os error 20)* on Linux (Windows, by reading the code: *i/o error: expected a directory: <path>*; macOS not measured). Exit `1` both, and the file is never read or changed. In `--format json` the 26 forms listed in the next entry go `io-failure` → `refused`; `cat` and `extract` keep `not-a-repository`.
- **The record of 0.65.0's linked `.prikk`, made whole (no id changes here).** 0.65.0's entry said the refusal in `--format json` is `refused`, without saying what it was before, and that is not true of every form. Measured on the published 0.64.0 and 0.65.0, for the 31 command forms whose help offers `--format json`:
  - **`io-failure` on 0.64.0, `refused` on 0.65.0 (26 forms):** `status`, `worktree-status`, `log`, `show`, `diff`, `tree`, `branch list`, `tag list`, `trust maintainer list`, `trust maintainer check`, `trust maintainer add`, `trust import`, `trust apply`, `checkout --patch-plan`, `merge-plan`, `bundle import`, `bundle preview`, `archive export`, `archive import`, `sync accept`, `sync pending`, `verify`, `doctor`, `unlock`, `format show` and `init`.
  - **`not-a-repository` on both: `cat` and `extract`.** It is the id these two give for every repository they cannot open; only their words changed.
  - **`archive verify`, `bundle verify` and `key status`** open no repository and exit `0` on both.
- **`cat` and `tree` beside a damaged file the read does not need** (`cat` of another file, `tree --prefix` over intact files): exit `1`, `damaged-repository` → exit `0` with the answer.
- **`trust maintainer remove` and `remove --plan-only`** name the branches writers will then refuse to build on and that `retire` keeps what the key signed: `writers will then refuse to build on: …` (after a removal, `writers will now refuse to build on: …`).
- **`trust maintainer remove --plan-only` and `retire --plan-only`** add `of these, N only closed branches reach: …` when N is not zero. The totals are unchanged.
- **`branch reopen`'s ways out are chosen by the kind of the first finding.** A removed key reads as before. For a retired key past its point, a record with no signature and a signature that does not verify, 0.65.0 offered to add the key back, which could not help.
- **A cut trust policy file no longer says that no key is adopted:** *precondition not met: no adopted maintainer key can be read: the trust policy container holds N byte(s) that are not a whole snapshot …*. `verify` gives it the same code, `PRIKK-TRUST-POLICY-INVALID`, with the new words in `message`.

### Fixed — `branch reopen` read the whole ancestry once for every state the branch had published

- Each `Block` is read once. At 10,000 blocks: **308 to 389 s → 1.2 to 1.6 s** for a reopen that succeeds, 307 s → 1.5 s for one that refuses, with the same findings. No output change.

### Fixed — `bundle export` took time that grew with the square of the history

- Each `Block` is read once (since 0.20.0 it was once for every state of the ref). At 10,000 blocks: **229 s → 0.4 s**. The bundle is byte for byte the same.

### Fixed — `bundle preview` took time that grew with the square of the history

- It searched for the common ancestor once from every shared `Block` (since 0.37.0), and ordered the bundle's objects by scanning them again and again (`bundle import` since 0.49.0; `bundle preview` runs the same since 0.58.0). Two branches sharing 10,000 blocks: **31 s → 1.3 s**. A 10,000-block bundle that shares nothing: **10.1 s → 0.23 s**. `bundle import` shares the ordering and writes the same files in the same order; its own time is spent writing to disk. No output change.

### Fixed — `verify`, `extract --claim` and `sync seal` read the same history again and again

- `verify` read both parents' whole ancestries for every merge `Block` (since 0.19.0). 2,238 blocks with 559 merges: **5.4 s → 0.47 s**.
- `extract --claim`, and `show` of a pending claim, read the sealed and received history once for every link of the claim chain (since 0.56.0). A 100-claim chain on 10,000 blocks: **12.9 s → 0.18 s** (`show` shares the walk and was not timed).
- `sync seal`, where the claims' parents are `Block`s held outside the target branch (since 0.57.0). 100 such claims on 10,000 blocks: **6.2 s → 1.9 s**.
- No output change in any of the three.

### Changed — breaking once: nothing is built on history the repository no longer trusts

- `seal`, `sync seal`, `merge` (both sides), `branch create --from`, `tag create` and `sync adopt-tag` check, before they write anything, that every record behind what they build on is signed by a key that counts, as `branch reopen` has since 0.65.0 and `verify` always has. The adopting imports ask the same of what they would adopt. `commit`, `uncommit`, `branch close`, `ref complete`, imports without `--adopt`, `sync accept` and every reader are unchanged.
- Later writes add well under a millisecond: only what is new is judged. `verify` never reads the cache, and a damaged cache file is a miss.

### Changed — breaking once: `verify` passes over what only closed branches reach

- A `Block`, `RefState` or `RefUpdate` signed by a removed key (or a retired one, past its point) that **no open branch, tag, received ref or other ref reaches** is a note, not a failure. `format upgrade`, which needs `verify` to pass, proceeds on such a repository. Everything else fails as before, including an unsigned record or a signature that does not verify.
- **A branch counts as closed only when the state that closed it is signed by a key that counts**, so a removed key's own close sets nothing aside. A closed branch cannot be closed again: where a compromised key closed one, `verify` keeps failing, and the way out is a copy of the trusted history in a new repository.

### Changed — `cat` reads the one file it prints, and `tree` holds one file at a time

- **Measured** on a 130-block history of one new 1 MiB file per block (checkpoints every 64 blocks): `cat` of a 2-byte file read **130.5 MB**, peak **142.6 MB** → **1.5 MB**, peak **8.9 MB** (0.135 s → 0.005 s); `cat` of a 1 MiB file, 130.5 MB / 142.4 MB → 1.5 MB / 9.5 MB; `tree` still reads 130.5 MB (a file's size is in the record that holds its bytes) at a peak of **142.3 MB → 10.6 MB**; `tree --prefix` over nothing, 130.5 MB / 141.9 MB → 1.5 MB / 8.9 MB. `extract`, `diff` and `show` are unchanged.
- **Damage:** a read that never needs a damaged checkpoint copy now succeeds without a warning. A read that needs one does what it did: it replays the whole history, warns and answers, and exits `1` only where the history cannot supply the file either. A read needs a copy when it prints or lists that file, or when a block after the checkpoint edits, replaces, renames or deletes it. `verify` finds the damage in every case.
- What `cat` and `tree` print on intact data is unchanged: 816 invocations gave byte-identical output and exit codes on the old and new binaries.

### Changed — `trust maintainer remove` reads the history to say what it will stop

- `remove` took 0.04 s and now takes 2.4 s at 10,000 blocks. `--plan-only` reads each object once however many branches reach it: with 40 more branches, 5.1 s → 2.6 s.

## 0.65.0 — 2026-12-07

### Upgrading

- **A `seal`, `merge --into` or `sync seal` onto a closed branch exited 0 on 0.64.0 and now exits 1; so do `commit` and `rollback-draft --append-inverse` onto one, and `branch create` over a closed name** (0.65.0). **A script that relied on any of them to open a closed branch by the way must run `prikk branch reopen heads/<name>` first.** Each refuses before its first write, so nothing is queued and nothing moves (see *Output changes*).
- **Two limits of the hold, stated here so a script does not assume more** (0.65.0): a binary of 0.64.0 or older still opens a closed branch by sealing onto it, so the hold is real only where every writer of the repository is 0.65.0 or newer (`ref complete` finishes such an interrupted publication as it was written); and closing does not protect against a holder of a trusted signing key, who can publish a reopen.
- **Writers onto history whose signer was removed behave as on 0.64.0** (0.65.0): `seal`, `merge`, `commit` and the others still build on it, and `verify` reports it. The scope's second half, *nothing is built on history the repository no longer trusts*, moved to 0.66.0, which opens with a measured design round. `branch reopen` is the one operation that refuses it today.
- **If you use `prikk-store` as a library:** `GatedOperation` gains `BranchReopen` and **stays exhaustive, by the rule stated in 0.57.0** (*a new variant is a compile error where it must be handled*), so an exhaustive `match` on it needs the new arm. The functions that publish or queue onto a branch (`merge` into a ref, `seal_from_accepted`, the commit authoring path, `rollback::draft`) now return the `branch-closed` refusal (`PrikkError::Refusal`) over a closed ref, where they published or queued; the publication itself refuses an open successor of a closed ref state that does not keep its target and take the next sequence.
- **If you use `prikk-store` as a library:** new at the crate root: `BRANCH_CLOSED_REFUSAL`, `branch_closed_refusal`, `reopen_clause`, `ensure_ref_may_be_extended`, `ensure_ref_not_closed`, `ensure_history_trusted` and `HistoryTrustFinding` (`#[non_exhaustive]`, new). Nothing was removed and no existing signature changed.

### Output changes

- **A closed branch stays closed** (0.65.0). **Before:** `seal`, `merge --into` and `sync seal` onto a closed branch exited 0 and published an open ref state over the closed one, reopening it without a word; `commit --ref heads/<closed>` and `rollback-draft --append-inverse --ref heads/<closed>` queued work a later `seal` then published; `branch create heads/<closed>` said only that the branch already exists. **After:** each refuses **before its first write** (exit 1, nothing queued, nothing moved) with *error: precondition not met: heads/<name> is closed; `prikk branch reopen heads/<name>` opens it again*, and so does a closed current branch for a writer that defaults to it (the sentence, then the way to work on another branch; `log`, `tree` and the other readers refuse it in 0.64.0's words, which do not advise a reopen). The publication itself refuses an open successor of a closed ref state that does not keep its target, so a writer that forgot to ask cannot open it either. Not refused, because none extends the branch: `branch create --from`, `tag create --target`, `merge --from` a closed branch, `uncommit`, `ref complete`, the `--adopt` imports and every reader. **The two limits of the hold are under *Upgrading*.**

- **`branch close` names the way back** (0.65.0). **Before:** *nothing was reclaimed; the pointer, its history, and every object remain, and the branch is recoverable*. **After:** *nothing was reclaimed; the pointer, its history, and every object remain; `prikk branch reopen heads/<name>` opens it again*. Text only; `branch close` has no JSON form.

- **`refusal-v1` has an id `branch-closed`** (0.65.0), the id of every refusal above. **It is typed but not printed yet:** none of those commands has a `--format json` form, so no document carries it today; it is documented in `json.md` so a consumer that later receives it reads the id and not the words.

- **`trust maintainer list` and `trust maintainer check` say what adopting a key lets it do** (0.65.0; text only, they have no JSON form for it). **Before:** *note: this is object trust, not ref authority -- an adopted key's signatures are accepted on objects it signed, but adopting a key never lets it move a ref by itself*. **After:** *note: adopting a key moves no ref by itself; from then on this repository accepts what that key signs, its seals, branch changes and closures included*. The head *object trust, not ref authority* is gone: a RefState is one of the objects whose signature adoption accepts, and a RefState is the ref. The behaviour is unchanged (measured on 0.64.0: a key adopted by `trust maintainer add` seals and closes branches from then on); the sentence now says it.

- **A `.prikk` that is a symbolic link is refused in words** (0.65.0). Every command that opens a repository, and `init` and `setup`, beside a `.prikk` that is a link (to a sound repository, or to nothing) now says *error: precondition not met: .prikk is a symbolic link (to <target>); prikk does not follow one for its repository directory: use the directory itself (run prikk where it is, or move it here)*. 0.64.0 and earlier said, on Linux, *error: i/o error: Not a directory (os error 20)* (Windows refused a reparse point in its own words, *refusing to resolve through a reparse point*, by reading the code; macOS is not measured). Exit `1` as before, nothing written and nothing followed (measured on every command; the repository the link points at is byte for byte what it was). In `--format json` it is `refusal-v1`'s `refused`, as every precondition without an id of its own.

### Added — `prikk branch reopen`

`prikk branch reopen heads/<name>` (0.65.0). Opens a closed branch again **with the same target**: one new open ref state (`update_seq + 1`, the closed state as its previous) under the ref's lock; it writes no worktree and queues nothing. It refuses a branch that is already open or does not exist, and **a branch whose history the repository no longer trusts**: a block anywhere in it (not only the tip) sealed by a signer that has since been *removed* (a *retired* signer passes), in `verify`'s own words, with the ways out told apart by what happened to the key (**a key removed by mistake is added back and retired; a compromised key is never advised back**, and the refusal names the newest block of the branch whose whole history is trusted, to make a new branch from, or says that none is free of that work). A gated operation, judged as the seal is.

## 0.64.0 — 2026-12-06

### Security

- **A `branch switch`, a writing `checkout` or a `merge` into the current branch widened a file the user had restricted: a tracked file set `0600` came out `0644`, readable by every local user.** **Affected:** 0.54.0 through 0.63.0 (measured on each); the writer that sets the mode has been in the code since 0.18.4 (read, not run). **Local only:** another account on the same machine, and a file you had narrowed; nothing received from a peer reaches it. `0640` and `0664` were set to `0644` the same way, the store's own files stayed `0600`, and `commit` records nothing for these bits, so nothing in the repository says it happened. **No advisory. Action: upgrade, and look at the files you restricted** (`ls -l`): a worktree 0.63.0 or earlier already switched or checked out holds `0644` where you had `0600`, and only you can say which. **0.64.0:** a file a writer keeps is not touched, a file it rewrites keeps its bits other than the executable one, and no bit you removed comes back; a file created by a run killed before its mode was set stays `0600`. See *Fixed — a switch or a checkout widened a file the user had restricted* below.
- **A `commit` beside a `checkout --patch-materialize[-delete]` recorded the other branch's files and deletions as yours, and `seal` then signed them.** **Affected:** every release through 0.63.0 (the patch checkouts took no lock from 0.0.1; measured on 0.63.0, earlier releases read, not run). **Local concurrency only:** it needs two prikk commands running in one repository at once; nothing received from a peer reaches it, and `verify` and `doctor` exit 0 over the result. **No advisory. Action: upgrade;** until then run no checkout beside another prikk command, and **to check a history you have**, look for a commit holding creations or deletions you did not make, at a time a checkout ran. **0.64.0:** both forms hold the active lock from before their first read to the end, and every other writer of the worktree takes it too. See *Fixed — a `commit` beside a patch checkout recorded another branch's files and deletions as yours* below.

### Upgrading

- **A `branch switch` costs about 17 ms more in each direction at 5,000 tracked files** (0.64.0; measured on tmpfs against 0.63.0: 142 ms there and back, now 177 ms; `worktree-status` is unchanged). The commands that judge a worktree clean now read each tracked file's mode as well as its bytes. **A script that expected `branch switch`, `checkout` or `merge` to put a file's executable bit back** now gets a refusal (see *Output changes*).
- **A writing `checkout` of another branch costs at most about 0.2 s more at 1,206 tracked files** (0.1 s at 288; 0.64.0). It now also reads the tree of the branch it leaves, to refuse where it would leave that branch's files behind (see *Output changes*). The bound is where the branch left is 63 blocks past its nearest checkpoint, the farthest it can be (a checkpoint falls at a ref's first block and every 64 blocks after); on a checkpoint it costs nothing more.
- **`commit` holds about 260 bytes more per tracked file** (0.64.0; about 16 MiB more at 64,000 files, 12.5% more than 0.63.0's tree, measured). Its cache now records each file's change time and identity, so an edit that keeps a file's size and modification time is no longer left out (see *Fixed*). **It grows with the file count as before:** the peak at 64,000 files over the peak at 32,000 is 1.87 in 0.63.0's tree and in this one.
- **If you use `prikk-store` as a library:** `FormatUpgradeOutcome::MarkerRestored` gains `anchor: Option<AnchorLevelled>`, so a pattern that names its fields needs `..`, and `AnchorLevelled` (new, `#[non_exhaustive]`) holds the anchor's record counts before and after.
- **If you use `prikk-store` as a library:** the four `materialize_patch_checkout*` functions now take the default active lock themselves, so a caller that holds it gets `LockConflict`; `Verdict::SubstitutedRecord` gains `nothing_published: bool`, so a pattern that names its fields needs `..`; `record_rename_declaration_under_lock` (new) records a declaration under a lock the caller already holds. `materialize_snapshot_checkout` takes the same lock too; `materialize_snapshot_checkout_under_lock` and the `materialize_patch_checkout*_under_lock_reporting_anchor` pair (new) write under one the caller holds. Every one of them now returns `Precondition` where the checkout would leave a file of the worktree's recorded tree that its ref does not have. `closed_current_branch` (new) names the current branch where it is closed. `BranchSwitchReport` (`#[non_exhaustive]`) gains `left_by_the_record: Option<String>`.
- **If you use `prikk-store` as a library:** `BundleAdoption::current_branch` and `ArchiveImportOptions::current_branch` are now a `CurrentBranchReader` (new: `fn(&RepositoryLayout) -> Option<String>`; the options' one is an `Option`), called once the import holds its locks, where they were the name itself. `commit_worktree_changes_signed_under_lock`, `append_rollback_draft_under_lock` and `execute_merge_under_lock` (new) write under an active lock the caller holds, for a caller that decides the ref from state a `branch switch` writes.
- **If you use `prikk-store` as a library:** more new, additive names: `RepositoryLayout::holds_nothing_yet_but_an_active_lock`, and `WayOut::SubstitutedRecordUnpublished` (`WayOut` is `#[non_exhaustive]`). `commit_index_stale_entries` on `RepositoryVerification` is under *Output changes*.
- **If you use `prikk-store` as a library:** `switch_branch`'s second argument is now a reader of the current branch (`impl FnOnce(&RepositoryLayout) -> Option<String>`), called once the switch holds the active lock, where it was the name itself (`Option<&str>`).

### Output changes

- **A mode change of a tracked file is a change wherever a worktree is judged** (0.64.0; see *Fixed* below). `worktree-status` exits as for any
  change over one; in `worktree-status-report-v1`, `clean` is `false`, `unchanged_files` no longer counts it, and `changes[]` holds a `modified`
  entry with a new `detail` text (no new key or `kind`). **A script that relied on `branch switch`, `checkout` or `merge` restoring a mode now
  gets a refusal** with exit `1`: restore the mode first, or commit it. **Where a filesystem cannot keep a `chmod` (FAT, exFAT), a mode is not a change** (see *Fixed* below). A declared rename's line says *mode also changes* only where `commit`
  records one (0.63.0 also said it for `0664` or `0600`).

- **`branch switch` names the branch it left as it was when it switched** (0.64.0). It reads the current branch under the active lock, so after waiting for another switch it prints *switched from <the branch that one left you on> to <branch>*; 0.63.0 printed the branch that was current when the command was typed.
- **`seal` reads the current branch under the active lock** (0.64.0). It seals onto the branch that is current when it writes. Over a held lock, its refusals about that branch (an incomplete publication of another ref, a current-branch pointer that does not resolve) now come after the wait, not before it.

- **`doctor` says what an unborn worktree record says over history** (0.64.0; `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`, as `init` of 0.56.0 through 0.63.0 left it). **Before:** *.prikk/worktree.baseline is still of heads/main, but the worktree already holds heads/main's files, as a switch stopped before it wrote the record leaves it*. **After:** *… says that nothing was written to this worktree, but heads/main has history and the worktree holds files of it*, and the recommendation says what the switch it names does beside a deleted or a changed file. In `doctor-report-v1` the `message` and `recommendation` text change; no code or key does. Other stale records keep the sentence. **Two more sentences over that record** (0.64.0). `commit` (and the commands that answer as it does) said *this worktree holds <branch>'s files and its record is still of <branch>*; it now says *this worktree's record says nothing was written here, but <branch> has history and the worktree holds files of it*. `branch switch <the current branch>` called a changed file of the branch *a file that is not part of the branch being left*; it now says *differs, and the worktree's record says nothing was written here*.
- **A writing checkout refuses where it would leave a file its ref does not have** (0.64.0). `checkout --patch-materialize`, `--patch-materialize-delete` and `--snapshot-materialize` over a worktree holding a file of its recorded tree that the ref lacks now exit `1` before writing anything, naming the files and a way on. **Laying one branch's files over another's, keeping both, ends here:** through 0.63.0 the checkout exited `0`. Use `branch switch`, or `--patch-materialize-delete` where it is named, or move the files aside. The same applies to the checkout's own ref where its tip no longer has a file (after a sealed `rollback-draft`), where only its queued commits hold one (the refusal names `seal`), and to a renamed file's old path. Into an empty worktree, or one already at the ref, nothing changes. **With no worktree record, the current branch is what is left**, as `branch switch` reads it: the checkout asks about its files, and its refusal says *file(s) of <branch>, the current branch (this worktree has no record)*. Where the current-branch pointer does not resolve either, nothing is asked. **With an unborn record of the current branch over its history, as with none**, a checkout of another ref asks about the current branch's files; its refusal then says *(this worktree's record says nothing was written here)*.
- **`branch switch` away from the current branch over an unborn record of it, where it has history, refuses a changed tracked file in words that lead out** (0.64.0). *the worktree is not clean against <branch>: <paths>; its record says nothing was written here, so `commit` cannot record these yet: move aside the files you changed, run `prikk branch switch <branch>` (it writes the record, and a file you deleted comes back), redo your changes and commit; or give the changes up: restore the files and switch …*; over a declared rename it first says to take it back with `prikk mv <new> <old>`. Exit 1, nothing written. Under a stopped run's marker and on a closed branch the sentences are the ones they were.
- **A stopped `checkout --patch-materialize-delete` is named by that form** (0.64.0). `status --format json`'s `interrupted_materialization.routes` (`status-report-v1`), `status`'s text, `doctor`'s `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION` recommendation and the refusals now say `prikk checkout --patch-materialize-delete --ref <ref>` where 0.63.0 named the non-delete form, and `--patch-materialize` and `--snapshot-materialize` no longer finish such a run: they refuse. The marker gains a second target line, `target checkout-delete <ref>`; 0.63.0 reading it ignores the line and names the non-delete form, as before.
- **`checkout --patch-materialize[-delete]`, `checkout --snapshot-materialize`, `mv` and `branch close` now wait for, or refuse over, the active lock, as `commit` and `branch switch` do** (0.64.0; see *Fixed* below). Beside another writer each waits up to 5 seconds (`PRIKK_LOCK_WAIT_SECONDS`), prints *waiting for the active lock held by pid N …* on stderr, then exits 1 with `lock conflict`; `mv`'s refusal ends *nothing was moved or declared*. A patch checkout also refuses while an `archive import` is unfinished (0.63.0 ran it). **A killed patch checkout, `branch close` or `mv` now leaves `.prikk/active/default/active.lock`** (a killed snapshot checkout already did), and every writer refuses until `prikk unlock --lock <path> --yes`; then a stopped checkout is finished by the command `status` names, a `mv` by running it again, a `branch close` by running it again or by the `ref complete` that `doctor` names.

- **`archive export` and `archive import --format json` answer `lock-conflict` over a held lock** (0.64.0; see *Fixed* below). `refusal-v1`'s `refusal` is `lock-conflict` and `details` is `{"holder_pid": N}` where the lock judge read a pid (`{}` with `PRIKK_LOCK_WAIT_SECONDS=0`, which never reads one), as for every other command; 0.60.0 through 0.63.0 printed `refused` and `details` `null`. This holds for `archive import` over the active lock or the object-store lock, and for `archive export` over the object-store lock. The text on stderr, the `message` and exit `1` are unchanged. A consumer that matched the words of `refused` for these two commands should match `lock-conflict`.
- **`init` over a killed `init`'s state says that another `init` may be creating it** (0.64.0; see *Fixed* below). Where `init` finds `.prikk/FORMAT` not written and the rest what a killed `init` leaves, it now refuses with *if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, the format marker .prikk/FORMAT is absent: an `init` did not finish here: `prikk init` finishes it*; 0.63.0 gave the second half alone, and no other command's sentence changes. `init` and `setup` over the lock a killed `init` or `setup` left now name `prikk unlock`, where a `setup` killed while it adopted the maintainer key had its rerun told that the directory *already holds a repository*. Exit `1`, as before.
- **`branch switch` over a current-branch pointer that does not resolve says whose files it replaced** (0.64.0). It prints *switched to <branch> (the previous current branch could not be resolved; the worktree record names <left>, whose files were the ones replaced or deleted)*, or, with no record, *(… could not be resolved and there is no worktree record, so nothing was replaced or deleted)*; 0.63.0 printed *(… could not be resolved, so nothing was replaced or deleted)* in both cases and left the files to be committed (see *Fixed* below).
- **A switch away from a closed current branch removes its files, and refuses over a change in words that lead out** (0.64.0). *the worktree is not clean against <branch>, which is closed: <paths>; keep a copy of your changes, restore those files, switch, then put your changes back: `prikk cat --path <path> --ref <block> --output <path> --force` restores one* … *(nothing was written)*. Exit `1`, nothing written. 0.63.0 exited `0` having left the closed branch's files.
- **A checkout, a switch or a producer counts a file it keeps as unchanged whatever its other permission bits** (0.64.0; see *Fixed* below). The checkouts' text lines *written files* and *unchanged files*, and `materialized_written_files` and `materialized_unchanged_files` in `bundle import` and `archive import --format json` (an `--adopt` that writes the worktree): a file that holds the bytes and the executable bit is unchanged, and is not touched, at `0600` or `0640`; 0.63.0 counted it written and set it to `0644`. A file the user restricted keeps its bits (see *Fixed* below).

- **`verify` and `doctor` now judge a commit-index entry that disagrees with its file alike, by what `commit` would do with it.** Where `commit` would trust the entry, so the file's edit
  would be left out of the next commit, **both exit `1`** (until now `doctor` exited `0` with a warning). Every other disagreeing entry is **a warning and exit `0` in both** (until now
  `verify` exited `1`): `commit` reads that file again. For a JSON consumer: `verify`'s `commit-index-divergence` and `doctor`'s `error` severity under
  `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE` now mean the first kind only; the second is the new `warning_counts.commit_index_stale_entries`, with the same `doctor` code at `warning`
  severity and the same repair (`doctor --rebuild-caches`). For a `prikk-store` library user: `RepositoryVerification::commit_index_divergences` holds the first kind, the new
  `commit_index_stale_entries` the second. `verify`'s text line now gives both counts, *commit-index divergences: N that `commit` would trust, M it reads again* (through
  0.63.0 its one number was every disagreeing entry).

- **What `branch switch` says when it clears a marker over a branch with no published history** (0.64.0). **Before:** *an interrupted command published nothing for <branch>, so it wrote nothing to the worktree; the marker is cleared. Run that command again …*. **After:** *an interrupted command published nothing for <branch>, and nothing is left to write to the worktree; the marker is cleared. If that command was publishing <branch>, run it again …*. The same path now also finishes a switch of that branch stopped after its record, which did write to the worktree.
- **A refused `branch switch heads/main` over an unusable `.prikk/current-branch` no longer writes the pointer** (0.64.0). With nothing published, 0.63.0 wrote it first and then could
  refuse with *"(nothing was written)"* (a queue whose worktree record is behind it, as after `doctor --discard-damaged-commits` removed a later commit). The refusal is the same and now
  true: the pointer is written once nothing can refuse the switch. Until its `seal` and second `switch` are run, `verify` and `doctor` go on reporting the pointer.

- **A format-9 repository that holds the trust chain's anchor is now held to it** (0.64.0). Where the chain does not agree with the anchor (cut, gone, or a record of the anchor that does not read), `verify` and `doctor` exit 1 with `PRIKK-TRUST-CHAIN-BROKEN`, and `trust maintainer list` and `check`, `trust export` and `import`, `seal`, `bundle import` and every trust writer refuse; 0.63.0 exited 0 with a warning, listed a removed key, and only `format upgrade` refused. Where it agrees, the `warning:` line and `PRIKK-DOCTOR-ANCHOR-NOT-READ` stay, with new text (*which format 9 holds the chain to and never adds to*); the code and `verify-report-v1`'s `warning_counts.anchor_not_read` keep their names. A format-9 repository with no anchor file is unchanged.
- **The lost-marker restore's `note:` says whether it wrote the chain's anchor, and by how many records** (`prikk format upgrade`, text only; it has no JSON form). Where it brought a far-behind anchor level: *… and the chain's anchor, which it brought from 1 record to 3; nothing else.* Where it did not write the anchor, the anchor is not named. 0.63.0 printed one sentence for both: *… and, only where the anchor was more than one record behind the chain, the anchor; nothing else.*
- **The way out over an unusable `.prikk/current-branch`, where nothing is published and the queue is damaged or has lost its owner, names the repair first** (see *Fixed* below). A JSON consumer sees it in `doctor-report-v1`: the `recommendation` of `PRIKK-DOCTOR-CURRENT-BRANCH`; in `verify`'s warning text; and in the `message` of `refusal-v1` where the pointer is what refuses. No code, id, exit status or key changes.

### Fixed — a switch or a checkout widened a file the user had restricted (security)

**Shipped in 0.63.0, and in every release back to 0.54.0, the earliest measured; the writer that sets a file's mode (`set_regular_file_mode_required`) has been there since 0.18.4, read from the code.** A **local-exposure** fix. Measured on 0.63.0: a tracked file the user had set `0600` came out `0644` after `branch switch`, `checkout --patch-materialize`, `--patch-materialize-delete`, `--snapshot-materialize` and `merge` into the current branch, whether the file was kept (the same on both branches) or rewritten. `0640` and `0664` were set to `0644` the same way. The store keeps its own files owner-only (`0600`), so a file the user had made readable by themselves alone was made readable by **every local user**, and the same content sat owner-only in the store. `commit` records nothing for these bits, so nothing in the repository said it had happened.

**Now** a writer gives a file the bits it had, other than the executable bit:

- **A file a writer keeps** (its content and its executable bit already what the state says) is not touched: no `chmod`, no rewrite, and a checkout counts it as *unchanged files* (a `0600` file used to be counted as *written*).
- **A file a writer rewrites or re-modes** keeps its permission bits. Setting the executable bit adds `x` only where the class can read the file (`0600` becomes `0700`, `0640` becomes `0750`, `0644` becomes `0755`); clearing it removes `x` from all three (`0700` becomes `0600`, `0755` becomes `0644`). No bit the user removed comes back.
- **A file a writer creates** where there was none is as it has been: `0644`, or `0755` where the state says executable.
- **A run stopped between a file's write and its mode** leaves the file `0600`, as before; running the same command again finishes it by the same rule (`0700` where the state says executable, not `0755`; a plain file stays `0600`). A file created by a killed run therefore ends narrower than an uninterrupted one, never wider.

`prikk cat --output <file> --force` and `extract` replace a file you name with the recorded copy and its recorded mode, by your own request; they are unchanged.

### Fixed — on a filesystem that cannot keep a `chmod`, `commit` recorded the mode the filesystem invented

**Shipped in 0.63.0, and in every release that records a mode** (`commit` has recorded a mode from the file's own mode since 0.2.0, read from the code; measured on 0.63.0). FAT and exFAT take a `chmod` and forget it, and show every file with the mode the mount was given. Measured on 0.63.0 with a real FAT mount (`fmask=0022`, `showexec`) and a real exFAT mount (`fmask=0022`):

- **exFAT, a repository made there:** every file recorded `100755`, scripts and notes alike. **FAT:** every file `100644`, a script's executable bit lost.
- **A Linux repository copied onto either:** `worktree-status` said *clean*, and the next `commit` silently recorded `change-perm` for files nobody had touched (`run.sh` losing its bit on FAT; `a.txt` and `d.txt` gaining one on exFAT), into history others share.

**Now** a root's filesystem is asked once per command whether it keeps an executable bit, and where it does not, **a mode is unobserved, as on Windows**: `commit` records no `change-perm`, a new file is recorded `100644`, an existing file's recorded mode is carried forward, no reader (`worktree-status`, the switch, the checkouts, `merge` and the other producers) counts a mode difference, and no writer sets or refuses over one. A real edit is seen as before. **Where the filesystem keeps one (ext4, btrfs, xfs, tmpfs, APFS), nothing changes from the entry below.**

- **How it is asked, by what the filesystem does and not by its name:** on Linux, an anonymous file (`O_TMPFILE`, no name, gone at close) in the root's directory is set `0700` and read back, then `0600`; nothing is written to the directory, and nothing is stored (an answer kept in the repository would be wrong after a copy to another filesystem). Where that cannot be made (FAT and exFAT do not offer it; a read-only mount cannot), the file prikk made itself answers: `.prikk/FORMAT` is created `0600`, and read back as anything else, the filesystem did not keep it. A repository with no `FORMAT` to read is taken to keep modes.
- **What a repository made on exFAT by an earlier prikk already holds** (`100755` everywhere) is not rewritten. On Linux, put it right by copying it to a Linux filesystem, `chmod +x` the files that are programs, and `commit`: the commit records `change-perm` for each file whose bit differs (measured: three files copied without modes, `chmod +x run.sh`, `commit` records `change-perm a.txt` and `b.txt`; the repository then reads *clean* on the Linux copy and on exFAT). A repository made on FAT already holds `100644`; a script that lost its bit is put back by the same `chmod +x` and `commit` on Linux.
- **A script made on FAT or exFAT is recorded without its executable bit**, as on Windows: the mount cannot say it is one. Carry the bit by committing from a Linux filesystem.
- **Read, not measured:** WSL's drives (with and without `metadata`), `ntfs-3g` with and without `permissions`, macOS FAT and exFAT (the second step answers there), network mounts, FAT with `fmask=0177` (every file reads `0600`, as a file prikk made does; a root that can make an anonymous file is not fooled by it, one that cannot is).

### Fixed — a switch dropped an uncommitted mode change without a word, and `worktree-status` called it clean

`commit` records whether a file is executable. The commands that judge whether a worktree is *clean*, or a file *unchanged*, compared bytes
only. So after `chmod +x` of a tracked file (or `chmod -x` of an executable one), `worktree-status` said *clean*, `branch switch` exited `0`
and the change was gone, back on the branch too. Measured on every release from 0.54.0 through 0.63.0. Each of these now counts what `commit`
would record, and where there is something to lose it refuses before its first write, as for a content change:

- `worktree-status`: the file is `modified`, *tracked file mode differs from the baseline (now executable)*, or *(no longer executable)*.
- `branch switch`, `merge` into the current branch, `branch create <the current branch> --from`, `sync seal` onto it, and `archive import
  --adopt` and `bundle import --adopt` that move it: *not clean … <path> (mode)*, or *(modified, mode)* where the content changed too.
- `checkout --patch-materialize` and `--snapshot-materialize`: *<path> (an existing file with a different mode)*.
  `--patch-materialize-delete` also keeps a file it would delete: *current file mode does not match delete precondition mode …*.
  `--patch-delete-plan` lists that file as *refused* with the same words and exits `1`; 0.63.0 listed it as deletable and exited `0`.
- An untracked file that already holds the bytes to be written, with the other mode, is in the way: *its mode is not the one to be written*.
- `commit`'s refusal over a stale worktree record names the way past a mode change as it does past a content change.
- `doctor` no longer says the worktree matches the branch, and `branch switch <the current branch>` no longer writes a missing record, over one.

Only the executable bit counts, as for `commit`: other permission bits (`0600`, `0664`) leave a file clean, and a command that keeps such a
file leaves its bits alone, and one that rewrites it keeps them (the entry above). Where the platform has no executable bit (Windows), or the filesystem cannot keep one (FAT, exFAT: the entry above), neither `commit` nor these
commands see a difference. A mode that only the target changes is still set, and a switch, checkout or merge stopped between a file's write
and its mode is finished by running its route again.

### Fixed — `archive export` and `archive import` said `refused`, not `lock-conflict`, over a held lock

**Shipped in 0.60.0 through 0.63.0.** Under `--format json`, a lock another writer held or a killed one left made both commands print `refusal-v1`'s fallback id `refused` with `details` `null`, where every other command printed `lock-conflict`: a consumer that reads the repository again after a lock conflict did not. **Both now print `lock-conflict` with its `details`.** The text on stderr, the `message` and the exit status are unchanged. Every `--format json` command was run over each lock a killed writer left; no other answered a held lock with another id. Before 0.60.0 neither command printed a document for it.

### Fixed — a format marker rewritten below 9 was believed, and `format upgrade` from there emptied the trust chain's anchor

**Shipped in 0.63.0.** A format-9 or format-10 repository whose `.prikk/FORMAT` was rewritten to 6, 7 or 8 (by hand, or by a restore of that one file from an older copy) opened, with `verify` and `doctor` at 0. `prikk format upgrade` then printed `upgraded from 8 to 10` and **wrote an empty anchor over the sound one**: `verify` and `doctor` exited 1 and no maintainer key was adopted. **Below format 9, a trust chain, witness or anchor that holds anything now means the marker is damaged.** Every command that opens the repository refuses, naming the files and `prikk format upgrade` (`refusal-v1`'s `damaged-repository`), and `init` refuses as well; `format upgrade` restores the marker as it restores a lost one: 10 where the anchor is there, which is held to the chain first, and 9 with its `limit:` line where it is not. **A repository 0.63.0 already left with an empty anchor this way** is restored from a sound copy: to `prikk` it reads as an anchor cut on its own, which stays broken. An empty file is not a record, so a repository left by a stopped upgrade still reads as the format its marker says. The lost-marker restore's text now says *the format it should name is not known* (it said *the number it held*, which a rewritten marker does not support). **A library caller** of `prikk-store` gets the same refusal from opening the repository.

### Fixed — a format marker rewritten below 9 adopted again a key the trust chain had removed

**Shipped in 0.63.0.** Formats 6 to 8 keep the adopted set in the policy snapshot; a format-9 or format-10 repository keeps its changes in the chain. Where a key had been adopted before the upgrade and removed after it, a marker rewritten to 8, 7 or 6 made every command read the snapshot again: **the removed key was adopted, signatures by it were accepted, and `verify` and `doctor` exited 0.** The same refusal, at open, closes it: no command reads the snapshot over a chain. This is a check of the trust files against the marker; it says nothing of a number rewritten among 6, 7 and 8.

### Fixed — `commit` left out an edit that kept a file's size and modification time

**Shipped since 0.57.0.** The commit index let `commit` skip reading a file whose size and modification time were the ones it had recorded. A file rewritten with both unchanged, as extracting an archive with normalized timestamps again, `cp -p` or `rsync -t` do, was then **left out of the commit**: `worktree-status` said `modified`, `commit` recorded only the other changes, and the next `commit` left it out again (`verify` exited 1 over the index). **The entry now also holds the file's change time, which no ordinary call sets, and its identity (device and inode; on Windows the change time and file id); any difference means the file is read.** The cache is `.prikk/cache/commit-index.v2`, no repository-format step: the first `commit` after upgrading reads every tracked file once and removes `commit-index.v1`; 0.63.0 reads a repository holding only `v2` by rebuilding its own `v1`. A `chmod` or a `touch` now costs one read of that file. **Still not told apart:** a rewrite that keeps size and modification time on a file system that keeps no change time of its own, or, on Windows, by a program that sets `ChangeTime` itself.

### Fixed — with nothing published, a substituted queued record asked for a restore from a backup

**Shipped in 0.63.0.** `PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-RECORD`, `-SUBSTITUTED-EARLIER-RECORD` and `verify`'s `substituted-record` way out named a sound copy of the sealed
history, of which a repository with nothing published has none, and the refusals of `commit`, `seal`, `uncommit` and `doctor --discard-damaged-commits`, `status`'s warning and a non-default
session's sentence said that *a copy is the way out*. There all of them now say to keep the directory, run `prikk setup <new-dir>`, copy the files there and commit them again. For a
JSON consumer: the same `kind` and codes; `repair.action` is `manual` there, instead of `sound-copy`, and instead of no repair for a non-default session's. Where something is published nothing changes.

### Fixed — with nothing published, the way out named a switch that refused until `seal` had run

**Shipped in 0.63.0.** Over an unusable `.prikk/current-branch` in a repository with nothing published, where `heads/main`'s queue holds commits the worktree's record is behind (after
`doctor --discard-damaged-commits` removed a later one), `verify`, `doctor` and `commit` named `prikk branch switch heads/main` alone, which refused. They now name
`prikk seal --allow-no-audit --ref heads/main` and then the switch. What the switch itself does is unchanged.

### Fixed — with nothing published and a damaged queue, the way out asked for a switch to a branch that exists, and none did

**Shipped in 0.63.0.** Over an unusable `.prikk/current-branch`, in a repository with nothing published and a queue that ends in an unfinished record, holds a damaged commit, or has lost its owner, the sentence was *run `prikk branch switch heads/<name>` to a branch that exists and is open …*. Where the queue had instead lost whole commits (cut short or emptied), it was *run `prikk branch switch heads/main`* alone, after which `commit` refused. **Now the sentence names the repair first** (`doctor --repair-wal-tail`, `--discard-damaged-commits` or `--restore-queue-target`), then the switch, with `seal` between them where the switch needs it. **Where no command repairs the queue** (a damaged record with sound ones behind it; no owner and an unfinished record together; a record that is not the one acknowledged), it says so and names `prikk setup <new-dir>`. What a switch is allowed to do does not change: these are words only.

### Fixed — a `commit` beside a patch checkout recorded another branch's files and deletions as yours (security)

**Shipped in 0.63.0, and in every release before it:** `checkout --patch-materialize` and `--patch-materialize-delete` took no lock from the first release that had them (0.0.1). Measured on 0.63.0: a `commit` running while `--patch-materialize-delete --ref <other>` wrote **recorded the other branch's files and its deletion beside your own change, on the current branch**; `seal` then sealed and signed them, and `verify` and `doctor` exited 0. The same checkout running as a `seal` or a `merge` finished left them for the next `commit` to record; one running as a `branch switch` did could write the checked-out branch's files into the switched-to worktree and, with `-delete`, remove a file of that branch. **Both forms now take the active lock before they read anything and hold it to the end:** a second writer waits and judges the worktree as the first left it, or is refused. Releases before 0.63.0 were read, not run. **To check a history you have:** the sign is a commit holding creations or deletions you did not make, at a time a checkout ran; nothing in the repository tells such a commit from an ordinary one. The lock holds prikk's own commands only, not an editor or a build writing the worktree.

### Fixed — a `commit` recorded the files a checkout of another branch had left

**Shipped in 0.63.0.** A writing checkout of a branch left in the worktree the files the checked-out-from tree had and the new one did not. **The next `commit` recorded them as files you had created**: onto the checked-out branch with `commit --ref`, or, following the refusal `commit` then printed, after a `branch switch`. `seal` signed them and `verify` and `doctor` exited 0. The checkout now refuses before its first write (see *Output changes*). **A worktree that 0.63.0 already left this way is not detected:** the left files look like files you added. Read `prikk worktree-status` before your next commit. Over a marker 0.63.0 left for a stopped `--patch-materialize-delete`, the non-delete command it names may now refuse; the `branch switch` or `-delete` command the refusal names finishes the run. **Where the worktree has no record, or one that says nothing was written over a branch that has history, 0.64.0 reads the current branch itself as what is being left** (see *Output changes*); where the pointer does not resolve either, nothing is asked. Where the record is behind (a `branch switch` of 0.63.0 or earlier killed between writing the pointer and the record leaves that), the check compares with the record as it is.

### Fixed — a switch away from a closed current branch left its files to be committed

**Shipped in 0.63.0.** After `branch close` of the current branch, `branch switch` to another said *nothing was replaced or deleted* and wrote only what was missing; **the next `commit` recorded the closed branch's own files on the new branch**. Where one of its files differed from the target's it refused as *in the way*. The switch now removes the closed branch's files as it does an open one's, and refuses, naming the files and the way on, where the worktree changed. A worktree already left this way is not detected: read `prikk worktree-status`.

### Fixed — a switch over an unreadable current-branch pointer left the files to be committed

**Shipped in 0.63.0.** Where `.prikk/current-branch` was unreadable or named no branch, `branch switch` said *nothing was replaced or deleted* and wrote only what was missing, so **the next `commit` recorded the files of the branch left as new files of yours**. The switch now takes the worktree record's tree as the one being left: it removes what the target lacks, replaces what the target has differently, says whose files they were, and refuses, naming them as *in the way*, where you changed one. As before, a file you deleted that the target has is written again, and with no record either nothing is removed.

### Fixed — the JSON page said `verify`'s `ways_out` was empty whenever the verdict was ok

**Shipped in 0.60.0** (the page; the behaviour is unchanged). `verify-report-v1`'s `ways_out` also holds the way out of three warnings, so `verdict.ok` `true` can stand beside `stale-temps`, `unjudgeable-temps` or `ref-publication` (a leftover file in `refs/tmp`). The page now says so. A consumer that read a non-empty `ways_out` as a failure should read `verdict.ok`.

### Fixed — 0.63.0's note on a stopped run's ref said more than shipped

**Shipped in 0.63.0** (the note and two pages; the behaviour is unchanged). *The ref a stopped run was writing could be closed or moved under it* said that `merge`, `sync seal` and `rollback-draft --append-inverse` onto that ref refuse until the run is finished. That holds for `rollback-draft --append-inverse`, and for `merge` and `sync seal` **onto a branch the worktree is not on**. Into the **current** branch, over a stopped run of that branch, a `merge` (and `sync seal`, `branch create --from` and the `--adopt` imports) **finishes** it: the new tip is written in full, what it lacks is removed and the marker is cleared; where the worktree was changed it refuses. The command and troubleshooting pages now say so.

### Fixed — a `branch switch` stopped at its last step left no marker and a record of the branch left

**Shipped in 0.63.0.** A switch cleared its marker and then wrote the worktree's record. Stopped between the two, it left the current branch and the files on the target, **no marker, and the record still naming the branch left**; `commit` refused naming the switch, but a checkout of the branch left compared with that record, exited `0` and left the target's files. The record is now written before the marker is cleared: a switch stopped there reads as interrupted, and running it again finishes it. A repository an earlier release left in that state is read as before.

### Fixed — a `branch switch` beside `commit`, `rollback-draft`, `merge` or an `--adopt` import crossed their branches

**Shipped in 0.63.0.** These commands read the current branch before they took the active lock, so a `branch switch` landing between the two was followed by work for the branch left. Measured on 0.63.0, with the command held between: a `commit` **was queued for the branch the worktree had just left** (where the two branches held the same files; otherwise it was refused); a `rollback-draft --append-inverse` was queued for it; a `merge` into it **wrote its merged files into the other branch's worktree**, and one into the branch being switched to published without writing them; `bundle import --adopt` and `archive import --adopt` of an unborn current branch wrote its files into the worktree switched away from it. Each command then exited 0, as did the switch. All now read the current branch under the lock, so the switch happens before them or after. `commit` and `rollback-draft` therefore take the lock before they report an unusable `.prikk/current-branch`: beside another writer they report the lock first. **To check a history you have:** a queued commit owned by a branch other than the current one (`prikk status`) where you committed without `--ref`, or a worktree holding files of a branch you did not switch to.

### Fixed — a checkout without `--ref` could write the branch that had stopped being current

**Shipped in 0.63.0** (`--snapshot-materialize`; the patch forms read their ref the same way and took no lock). The current branch was read before the lock, so a `branch switch` landing in between was followed by a checkout of the old branch, and `commit` then refused over the record. The branch is now read under the lock.

### Fixed — a snapshot checkout could write a snapshot the branch had already moved past

**Shipped in 0.63.0.** `checkout --snapshot-materialize` read its snapshot before it took the lock. A `commit` and `seal` that finished between the two, deleting a file, left the checkout **writing the old snapshot, restoring the deleted file, and exiting 0**; `commit` then refused over the stale worktree record. It now takes the lock first and reads what the branch holds after the wait.

### Fixed — `mv` moved the file before it took the lock

**Shipped in 0.63.0** (`mv` since 0.38.0). Beside a running `commit`, the file was renamed at once and **recorded as a deletion and a creation**, and the declaration was then stored for a move already committed; where the lock stayed held, `mv` **moved the file and then refused**, without saying it had moved; and over a worktree whose snapshot is not replay-verified it moved the file and then refused. `mv` now takes the lock before it looks at either path, makes every check before the rename, and holds the lock until the move is declared.

### Fixed — `branch close` held no lock beside another writer

**Shipped in 0.63.0.** A `commit` queued while `branch close` ran left a closed branch owning a queued commit, a state `close` itself refuses to make; and a `branch switch` to the branch being closed succeeded beside the close, leaving the current branch closed. `branch close` now takes the active lock before its checks and holds it: the other command waits and sees the result. Over the queued commit the close refuses; after the close the switch refuses. Closing the current branch is allowed as before, so a close that runs after a switch to that branch still does it.

### Fixed — `init` wrote a missing worktree record without the lock

**Shipped in 0.63.0.** Where `init` (or `setup`) found no worktree record it wrote one for `heads/main` without the active lock. A `branch switch` writing the record at the same moment could have its record replaced, or leave `init` exiting 1 saying *another `prikk init` was creating …*. Both now take the lock, look again under it, and write only where the record is still missing; a record that is there is left, with no lock taken. A run killed while it held the lock leaves it: `init` and `setup` refuse naming `prikk unlock`, and the same command finishes after it. So now does a `setup` killed while it adopted the maintainer key: 0.63.0 told its rerun that the directory *already holds a repository*, while the next `commit` refused over the lock. The second lock widened a window among several `init`s at once, where a loser was told only that *an `init` did not finish here* while one was running (0.63.0's sentence for a killed `init`). `init` now says both: *if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, …* and then that sentence.

### Fixed — `init` over published history wrote an unborn record, and the next switch left files to be committed

**Shipped in 0.56.0 and still in 0.63.0** (measured on 0.56.0, 0.57.0 and 0.63.0). Where the worktree record was missing or empty, `init` wrote one saying `heads/main` had nothing, in a repository where it was published. `doctor` reported a record behind; a `branch switch` then exited 0 and left the files of `main` that the other branch does not have, and the next `commit` recorded them there as yours. `init` and `setup` now write the record only where the repository holds nothing (no published ref, nothing queued). Elsewhere they write none, and a switch reads what it is leaving from the branch. A record an earlier release wrote this way stays on disk; what 0.64.0 reads where it meets one is the next entry.

### Fixed — a switch away from a branch with `init`'s unborn record kept its files to be committed

**Shipped in 0.56.0 through 0.63.0**, for records `init` wrote over history (the entry above). Such a record says nothing was written to the worktree, and `branch switch` to another branch believed it: it exited 0, **kept the files of the branch left that the target does not have, for the next `commit` to record on the target**, and dropped an uncommitted deletion without a word. **Where the record is unborn, names the current branch and that branch has history, a switch to another branch, and a checkout of another ref, now read the branch itself as what is being left**, as with no record: unchanged files the target lacks are removed, and a changed one refuses the switch. `branch switch` to the current branch and a checkout of it read the record as before: that is how `doctor`'s way out works, and how a command stopped before its first worktree write, whose record is true, is finished. A record naming another branch is unchanged.

## 0.63.0 — 2026-12-04

### Upgrading

- **A new repository is format 10, and `prikk format upgrade` moves a format-6, 7, 8 or 9 one to it** (new in 0.63.0: the trust chain's anchor, RFC 172 §11). **Who refuses whom:**
  - **0.62.0 and earlier refuse a format-10 repository at open**, uniformly, with `unsupported format version: 10` (measured on the published 0.62.0), instead of appending to the chain without the anchor. An existing repository does not move until `prikk format upgrade` is run on it.
  - **Formats 8 and 9 are what 0.62.0 made, byte for byte** (measured against the published 0.62.0, `init --repository-format 8` and `9`), and 0.63.0 neither writes nor reads an anchor in them (`verify` and `doctor` say that one is there, below); 0.61.0 and 0.62.0 open a format-9 repository that holds an `.prikk/anchor/` (measured: they ignore it).
  - **A format-10 repository's bundles and archives still declare format 8**, as a format-9 one's do: the anchor never travels, so every receiver that knows format 8 imports them.
  - **`format upgrade` derives the trust set first** (a broken chain or witness is refused, and no anchor is made from one), completes the witness if a killed trust writer left the chain one record ahead, **writes `.prikk/anchor/trust.container` whole from the witness (and the witness, empty, where a format-6, 7 or 8 repository has none), then overwrites the marker**. A kill before the anchor's rename leaves the repository as it was; after it and before the marker, a format-9 repository holding an anchor file, which the run again completes. **An anchor file already there is held to the chain first, before anything is written (the marker included): every whole record it holds must name the chain's record at that place with that tip, the chain may be any number of records ahead (a format-9 writer after a killed upgrade appends without the anchor), and anything else is `PRIKK-TRUST-CHAIN-BROKEN`'s sentence and the sound-copy way out.** The lost-marker restore holds it too, **and writes format 10 where the anchor is there** (below), so the way out the marker's own sentence names neither erases what the anchor caught nor stops reading it. **`doctor --recovery-restore` writes the anchor back** after a `--repair-tails` cut (it is on the restore's repair list, as the chain and its witness are). A torn tail on the old anchor is no loss. It writes no chain record. `init` at format 10 writes the witness and the anchor, empty.
  - **At format 10 an absent anchor, or an absent witness, is `PRIKK-TRUST-CHAIN-BROKEN`**, not a fallback to the root epoch. What this closes: the chain and its witness deleted or cut together, and `trust/` restored from an older copy with the rest newer (silent at format 9). What it does not: all of `.prikk` restored to one older state, and a consistent rewrite of the chain, the witness and the anchor (`trust-threat-model.md`).
  - **`prikk init --repository-format 8|9|10`.**
  - **A lost or damaged marker is restored as format 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there, whatever it holds, and as 9 where it is not** (0.62.0 and earlier have no anchor and restore 9). Before 10 is written the anchor is held to the chain, the witness must be there, and an anchor more than one record behind the chain (a `format upgrade` stopped after the anchor, then an older writer) is brought level. **The limit:** a format-10 repository that lost its anchor as well as its marker is restored as 9, and from then on the anchor does not protect it; the command says so, and the run again moves it to 10 with an anchor made from the chain as it is then.
- **A script that stages a repository for a server on an older prikk names the format** (0.63.0): `init` without the flag, and `setup`, now make 10, which 0.62.0 refuses at open. `prikk format show --format json` on the live repository says its format; `prikk init <new-dir> --repository-format <that format>` makes the stage at it.
- **A script may now be refused where it was not** (0.63.0; exit `1`, nothing written). Over a checkout or branch switch that stopped part-way, `branch switch`, `checkout`, `merge`, `branch create --from`, `branch close`, `sync seal`, `rollback-draft --append-inverse` and `archive`/`bundle import --adopt` refuse where the run would not finish the stopped one, and name the command that does: run it, then the script's command again. `commit` refuses a new file named like a temporary prikk leaves; delete or rename it.
- **If you use `prikk-store` as a library:** two changes can stop a build. `RepositoryFormat` has a new variant, `V10` (the enum is not `#[non_exhaustive]`, so an exhaustive `match` needs an arm). `PatchMaterializationReport` gains `removed_temporaries` and is now `#[non_exhaustive]`: a struct literal outside the crate no longer compiles, and a pattern needs `..`. The rest is additive: `BranchSwitchReport` gains `removed_temporaries`, `pointer_completed` and `interrupted_marker_cleared`; `SnapshotMaterializationReport` and `CurrentBranchMaterializeReport` gain `removed_temporaries`; `MergeExecutionReport` and `ArchiveImportReport` gain `materialized_removed_temporaries`, and `RepositoryVerification` gains `anchor_not_read` (all of these are `#[non_exhaustive]` already); new functions `current_branch_way_out`, `with_current_branch_way_out`, `interrupted_materialization_command` and `refuse_while_a_stopped_run_names`; a new enum `WayOutReader`, which the first two take; new methods `RepositoryFormat::has_trust_anchor`, `RepositoryLayout::trust_anchor_dir` and `trust_anchor_container_path`, and `RepositoryLayout::init_at_format` accepts 10. `prikk-error`, `prikk-crypto`, `prikk-hash`, `prikk-object`, `prikk-replay` and `prikk-ffi` have no public change.

### Output changes

- **The new details of `PRIKK-TRUST-CHAIN-BROKEN`** (0.63.0, format 10 only; `verify`, `doctor`, every refusal of a trust reader or writer): *the chain's anchor (`.prikk/anchor/trust.container`, outside `.prikk/trust/`) is absent …*, *the chain holds N record(s) and its anchor (outside `.prikk/trust/`) records M …*, and *the chain's witness (`.prikk/trust/witness.container`) is absent …*; the code, the kind and the sound-copy way out are the chain's own.
- **`verify` and `doctor` print `trailing partial trust anchor bytes: N` only when the anchor has a torn tail or damage** (0.63.0; `verify-report-v1`'s `trailing_partial_bytes[].container`, an open set, gains `trust-anchor`), the eleventh appended-file row, quiet while whole as the chain's and the witness's rows are (so a clean format-10 repository's `verify` text is a clean format-9 one's), and **`doctor --repair-tails` prints `trust anchor: nothing to repair` (or what it cut)**, the thirteenth file it covers.
- **`prikk format upgrade`'s note** (0.63.0) says what it wrote: *the chain's anchor (.prikk/anchor/trust.container), the chain's witness when the repository had none, the marker and, through the verification it ran, the replay-verified cache*; the first line is `repository format: upgraded from N to 10`.
- **`verify` and `doctor` name a format-9 repository that holds the chain's anchor** (0.63.0): a new `warning:` line in `verify` (*this format-9 repository holds the trust chain's anchor …, which is read at format 10 only: run `prikk format upgrade` …*), a new `verify-report-v1` key `warning_counts.anchor_not_read` (`0` or `1`), and a new code **`PRIKK-DOCTOR-ANCHOR-NOT-READ`** (`warning`, repair `manual`) in `doctor-report-v1`'s open code set. **Exit codes do not change.** An upgrade to 10 stopped after the anchor's rename leaves this state, and the upgrade completes it; where the marker was written back to 9 and the chain cut, the upgrade refuses with the chain's sentence. At format 9 the chain is not held to the anchor.
- **`init-v1` and `format-show-v1`** (0.63.0): `format` is 8, 9 or 10 for `init` (10 without the flag); `format-show-v1`'s `current` is 10 and its `format` may be 10. The usage line and `--help` name `--repository-format 8|9|10`; a lost or damaged marker's sentence names `6, 7, 8, 9 or 10`, and `11` is the first number a prikk reports as unsupported. **That sentence now says what the restore writes**, *format 9, or 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there*, in place of 0.61.0's *prikk before 0.61.0 does not open format 9*. **`format upgrade`'s own lines over a lost marker** say which it wrote and why (*The chain's anchor … is here, so the repository is now format 10*, or *No chain anchor … is here, so the repository is now format 9*), and at 9 add a `limit:` line.
- **`prikk doctor` reports a left-over `trust import` journal** (0.63.0; external review 065): new code **`PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`** (`warning`) in `doctor-report-v1`'s open code set. A kill during `trust import` leaves `.prikk/trust/import.journal` in one of three states (a journal alone; a journal and a prefix of the record; the whole record and the journal), which `verify` and `doctor` read as healthy and which another file's import refused without a way out. **`doctor` now reports all three, and a journal placed by hand beside a whole record, with the hash the journal records and the two ways on, each typeable:** `prikk trust import <the file whose sha256 is …>` (it completes the import, or with everything written removes the journal), or a new stage, `prikk init <new-dir>` (the stage was fresh, and nothing else was written to it). The `repair` is `manual`: **`doctor` repairs nothing here and there is no new command** (removing the journal by hand over a prefix leaves a stage that refuses every file). **`verify` is unchanged.** **The refusal of a different file over a journal** (`trust import`, `refusal-v1` id `trust-record-exists`, unchanged; exit 1; nothing written) **gains the same two ways**, and names the journal's hash; a journal that does not read names the new stage alone.
- **A `lock conflict` refusal for a lock whose holder appears to be running says to wait, and no longer names `prikk unlock`** (0.63.0; `refusal-v1` id `lock-conflict`, exit 1 and `details` unchanged). **Measured on this tree's build, for all nine lock kinds** (the active lock, a ref lock, the five containers' locks; each under a command that takes it, with a holder that is gone and one that is alive, and a real `bundle import` killed mid-write): **a lock whose holder is gone already named its way out**, `run \`prikk unlock\` to list held locks, or \`prikk unlock --lock <path>\` to clear one once the process that held it is confirmed gone`, with the lock's own path, and following it clears the lock and lets the command run. **A lock whose holder appears to be running** (the wait of `PRIKK_LOCK_WAIT_SECONDS`, 5 s by default, ran out) **named `prikk unlock` beside the words for the wait**, though `prikk unlock` refuses such a holder. **Before:** `… -- run \`prikk unlock\` to list held locks, or \`prikk unlock --lock <path>\` to clear one once the process that held it is confirmed gone (waited 5 s: pid 1234 still appears to be running)`. **After:** `… -- its holder, pid 1234, appears to be running: wait for that process to finish, then run the command again (waited 5 s: pid 1234 still appears to be running)`. A wait of `0` never judges the holder, so its sentence is the first one for every holder.
- **`commit` refuses a new file named like a worktree temporary, and the commands that write the worktree say when they removed one** (0.63.0). The refusal (exit 1, nothing written): *refusing to commit: `<path>` is a temporary file prikk leaves when it is stopped while writing `<name>`; delete it, or rename it if it is yours (nothing was written)*; several are named in one sentence. The shape is `<name>.tmp.<digits>.<32 lowercase hex>` to the end of the name. The line, on **stderr** (no JSON document changes), from `checkout`, `branch switch`, `branch create --from`, `merge`, `sync seal` and `archive`/`bundle import --adopt`: *removed N temporary file(s) a stopped run left beside the files this run wrote (each held only the start of what was written)* (see the worktree-write entry below).
- **`prikk doctor` reports a worktree record left behind by a stopped switch** (0.63.0): new code **`PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`** (`warning`) in `doctor-report-v1`'s open code set. In that state the refusals of `commit`, `branch switch` and the commands that bring the worktree along name `prikk branch switch <the current branch>` (see the `branch switch` entry below).
- **While a checkout or switch is stopped part-way, `status`, `status --format json` and `doctor` name one command** (0.63.0): the one that finishes the stopped run, the same `commit` names. `status-report-v1`'s `interrupted_materialization.routes` holds that one command; it used to hold two on the current branch, and following them did not always finish the stopped run (see the worktree-write entry below). Only where the marker names no target does it name the current branch's commands: two, or the switch alone where that branch has no published history. The text line and `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`'s recommendation name the same. A *not clean* refusal over a stopped run names it too, and no longer offers a `commit`, which refuses there.
- **A run over a stopped checkout or switch that would not finish it now refuses** (0.63.0; exit `1`, nothing written; `refusal-v1` id `refused` where the command has a JSON form): *a switch of heads/x stopped part-way; run `prikk branch switch heads/x` to finish it first, then run this command again* (or *a checkout of …*). **Before** (0.62.0), `branch switch` and the checkouts exited `0` and cleared the marker, and `branch close`, `merge` and `rollback-draft --append-inverse` onto the stopped run's ref succeeded; `branch create --from`, `sync seal` and the `--adopt` imports refuse the same way. A refusal that the worktree is not clean, met over a stopped run, says *restore or move aside any of these that you changed, then …* with that run's command (see the worktree-write entries below).
- **Refusals where the worktree's record is older than its files, or than your branch** (0.63.0). *not clean* offered *commit it, or restore those files,* in every state; where a commit would record what prikk wrote it now says *restore those files*, or, where the files are the branch's own, *this worktree holds heads/x's files and its record is still of heads/y: run `prikk branch switch heads/x`, which writes it, before …*. `commit`'s *worktree has no node-addressed changes to commit* gains the same switch in that state, and the stale-record refusal no longer offers a `commit` where the record says when that commit would record what prikk wrote.
- **The way out over an unusable `.prikk/current-branch`** (0.63.0; `verify`'s warning, `doctor`'s recommendation, and the refusal of `commit` and of every command that reads the default branch). **Before:** *run `prikk branch switch heads/<name>` to a branch that exists and is open, or `prikk branch create` the branch the pointer names*. **After:** one sentence for the repository's state: the switch to `heads/main`; or `seal` the queue's ref and switch to it; or the switch to a branch that exists, with `branch create heads/<new> --from heads/<name>` where none is open (see the `init` entry below). **It says that `--ref` still works only where the command takes it and something is published:** there `doctor`, `verify` and the refusal of a command that takes `--ref` end with *`--ref` given explicitly still works meanwhile*, and the refusal of one that takes none (`diff`, `branch create`, `branch switch`, `doctor --rebuild-caches`) does not; with nothing published none of them says it (0.62.0's `doctor` and `verify` did).
- **`branch switch`** (0.63.0). It now exits `0` where it refused: over an unusable pointer with nothing published it writes the pointer (*the previous current branch could not be resolved; `.prikk/current-branch` now names heads/main*); over an interrupted first publication it clears the marker (*an interrupted command published nothing for <branch> …*); and run again it finishes a switch stopped before its record. A switch to the current branch that has files to bring up to date says *brought the worktree up to date with heads/x*, not *switched from heads/x to heads/x* (*already on heads/x* is as before). A switch to a branch that does not exist no longer always says *run `prikk branch create <branch>` first*: it names `--from`, or the queue's `seal`, or says nothing is published to create it from.
- **`trust maintainer list` over a current branch that gives no block** (0.63.0, format 9 or 10). **Before:** exit `1` with the pointer's refusal, or over damaged refs the damage's (`refusal-v1` id `refused` for both). **After:** exit `0`, `for_a_statement.in_history` `null`, and the text line `for a statement: --trust-tip <hash> (a statement cannot be made here: <why>)`, `<why>` being the sentence the refusal had. Where `heads/main` has no block and another branch has one, the line's `(… and no branch has one)` is now `(a statement cannot be made here: the current branch heads/main has no block yet, …)`.
- **Every sentence that sends you to `format upgrade` names format 10** (0.63.0): `init --repository-format` over a repository of another format, `trust maintainer retire` and `rotate`, `trust apply`, `trust import` into an older stage, a non-ASCII path in an older repository (`commit`, `verify`, `doctor`); the retired formats' sentences require *format 6, 7, 8, 9 or 10*; `init`'s usage error takes *8, 9 or 10*. `--help`'s lines for `init`, `format upgrade` and `trust maintainer list` say the same.

### Fixed — a killed `init` or `setup` could leave `.prikk/current-branch` empty, so no commit could be made and no command cleared it

**Shipped since the pointer was introduced (0.42.0); measured on the published 0.60.0, 0.61.0 and 0.62.0** (external review 067). `init` wrote the pointer by creating the file and then writing `heads/main\n`; **a kill between the two left it empty.** `verify` and `doctor` exit 0 (`doctor` warns `PRIKK-DOCTOR-CURRENT-BRANCH`), a rerun of `init` or `setup` said it had finished and left it empty, **`commit` refused** (*`.prikk/current-branch` is malformed (no trailing newline)*), and **neither way out the warning named worked**: `branch switch heads/main` said *heads/main does not exist* and `branch create heads/main` refused too (in a repository with nothing published `create` cannot make the unborn default, so "switch to it or create it" was a loop). Nothing is damaged: the repository holds no history.

- **`init` writes the pointer whole**, through a temporary file and a rename, as 0.59.0 wrote `FORMAT`: a kill leaves no file or the whole file (and at most a `current-branch.tmp.*`, which a rerun accepts as a killed `init`'s). The real-kill sweep's `init` and `setup` rows now judge that the repository **works** after the kill and the rerun (the tree equals a clean run's, and a `commit` succeeds), not only that `verify` passes.
- **A rerun of `init` completes an EMPTY pointer** (zero bytes only) in a repository with no published ref, nothing queued and no switch marker pending, **with a key adopted or not**: what 0.60.0 to 0.62.0 left when a killed `setup` was run again. A pointer that holds anything else, a branch someone switched to included, is never touched. `setup` itself still refuses a repository with a key adopted (*already holds a repository*); `init` is the verb that completes the pointer there.
- **`prikk branch switch heads/main` writes the pointer when it cannot be resolved** (empty, malformed, or naming a branch that does not exist) **and nothing is published** (no ref anywhere) **and `heads/main` is the unborn default**, whether nothing is queued or the queue is `heads/main`'s own (the self-switch: the warning's own `--ref heads/main` leads to it), **and no switch marker is pending** (a torn switch is named by its marker and finished by the switch it names, never overwritten). It says *the previous current branch could not be resolved; `.prikk/current-branch` now names heads/main*. **With any branch published, a broken pointer grants nothing a whole one refuses**: `switch heads/main` refuses as it does over a whole pointer, and the way out is the switch to a branch that exists. A switch to the unborn default over a whole pointer is unchanged; naming the branch the worktree is already on says *brought the worktree up to date*, not *switched from heads/main to heads/main*.
- **The way out is one sentence from one function, and every named way out works** (`doctor`'s recommendation, `verify`'s warning and the refusal of `commit` and every command that reads the default ref; the switch's own condition is the same predicate): **nothing published and nothing queued, or the queue is `heads/main`'s:** `prikk branch switch heads/main`. **Nothing published and the queue belongs to another ref:** `prikk seal --allow-no-audit --ref <owner>`, then `prikk branch switch <owner>` (switching first, or to `heads/main`, refuses and says so). **Anything published:** `branch switch heads/<name>` to a branch that exists and is open; where none is, `branch create heads/<new> --from heads/<name>` makes one (it used to offer `branch create` of the branch the pointer names, which refuses over a broken pointer). **A switch marked interrupted:** its own sentence (*a branch switch to heads/t was interrupted; run `prikk branch switch heads/t` to finish it.*), once and with no other way beside it. A switch to a missing branch over a broken pointer names the same way out; over a healthy pointer it still says `branch create` first, which works there. A refusal that used to say only *`.prikk/current-branch` is malformed …* now ends with that sentence; the store's own layer, which cannot ask, names `prikk doctor`. Damage met while reading the branch the pointer names keeps its own sentence, and no command is added where the repository's state cannot be read: a switch is no way out of damage. Over an unresolvable pointer, and for a ref whose own commits are queued, no `branch switch` refusal says *run `prikk branch create …` first*.
- **The class, judged:** every production site that creates a file and then writes content into it is listed with what a kill between the two leaves, who reads it and which command clears it, **measured**; a new site is a red test until judged (`content_creators_gate`). **Ten sites, none converted: each one's state is read as nothing or is cleared by a command that works** (an empty `declarations`, `witness`, `worktree.baseline` or `import/journal`; a torn first frame of `recovery/log`; an empty `ref-name` or an empty pointer under a switch marker, each cleared by the verb its refusal names; a candidate an interrupted `--recovery-restore` created and did not write, finished by running it again).
- **No `### Security` entry:** nothing was at risk; the repository held no history.

### Fixed — a first publication onto the unborn current branch, interrupted, left a state every named command refused; a refusal could name a `branch create` that refused

**Shipped:** the first since the publishing commands began marking the worktree before they publish (0.56.0; `bundle import --adopt` since 0.57.0, when it was added), the second since `branch switch` was added (0.42.0). Measured on the published 0.62.0: the first for `bundle import --adopt`, and the second.

- **The dead end.** `bundle import --adopt` into a new repository (what a clone is), `archive import --adopt` after `doctor --cancel-import`, and the first `sync seal` or `branch create --from` onto an unborn current branch mark the worktree, then publish. Stopped between the two, `commit` named `prikk branch switch <branch>`, which answered `does not exist; run `prikk branch create <branch>` first`, which refused. Only running the stopped command again worked, and nothing said so.
- **`prikk branch switch <the current branch>` now clears that marker** when the branch has no published history and the worktree's record does not show the worktree behind it, writes no worktree file, and says: `an interrupted command published nothing for <branch>, so it wrote nothing to the worktree; the marker is cleared. Run that command again (for example `prikk bundle import --input <file> --adopt`).` Where the record is behind, the switch brings the worktree up to date as before.
- **`doctor` and `status` no longer name a `checkout --patch-materialize` of the current branch** for an interrupted materialization when that branch has no published history: it refuses there. Nor does `status-report-v1`'s `interrupted_materialization.routes`.
- **A `branch switch` to a branch that does not exist names `branch create` only in a form that works:** with `--from heads/<name>` where the current branch has no published history but another branch does; no command where nothing is published (`<branch> does not exist, and nothing is published to create it from`); `branch create <branch>` as before elsewhere.
- **One way out per refusal:** where a refusal over `.prikk/current-branch` can say the command, it no longer also says that `prikk doctor` names the way out.

### Fixed — a stopped worktree write could leave what prikk wrote to be committed as yours, or a `branch switch` that could not be finished

**Shipped:** by the history, for the `branch switch`, since the worktree's record has been written after the interrupted marker is cleared (0.56.0). Everything below was measured on the published 0.62.0.

- **A temporary file recorded as your file.** A command stopped while writing a worktree file could leave a `<name>.tmp.<pid>.<hex>` file that the next commit recorded. **Now** the run that writes `<name>` again removes such a file beside it, only when what it holds is the start of what that run writes and your history does not track it, and says how many it removed; `commit` refuses a new file of exactly that shape, names it, and asks you to delete it, or rename it if it is yours.
- **A stopped checkout recorded under the branch it left.** A stopped checkout could leave the worktree recorded under the branch it left, so the next commit recorded the other branch's files. **Now** both checkouts write the worktree's record before they clear their interrupted marker: one stopped between the two is refused by `commit`, which names the checkout, and running it finishes it.
- **Wrong content in a commit.** A `branch switch` killed after it wrote the files and before it wrote the worktree's record left the current branch already switched, `doctor` silent, and the same switch refusing `the worktree is not clean`. That refusal advised `prikk commit --ref <the branch left>`, which exited 0 and queued a commit nobody made: **its patch lists the target branch's files** as changes on the branch left (`create-file` for a file only the target has, `edit-text` where the two differ, `delete-file` where the target has none).
- **If you have such a queued commit, do not seal it.** `prikk uncommit <patch-id>` takes it out of the queue and changes no file (the id is in the commit's output and in `prikk status --format json`; it takes the newest queued commit, so take later ones back first). Then run `prikk branch switch <the current branch>`.
- **Now** `prikk branch switch <the current branch>` finishes that switch: a path that already holds the branch's bytes, or is absent where the branch has none, is not in the way. `doctor` warns `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND` (new), `commit` and the commands that refuse in that state name the switch, and none offers a commit of what the switch wrote. A switch between two different branches checks as before.
- **A command run over a stopped switch or checkout of another branch cleared its marker and left the stopped run's files to be committed.** After a stopped `checkout` or `branch switch` of another branch, `status` and `doctor` named `prikk checkout --patch-materialize --ref <the current branch>` or `prikk branch switch <the current branch>`; either exited 0, and the next commit recorded a file the stopped run had written (`create-file`). After a stopped `merge`, that checkout did the same with a file the merge removes. A plain `checkout` of the stopped switch's own ref, which removes no file, led the same way once the switch was run again. **Now only the run that finishes a stopped one clears its marker:** a `branch switch` or checkout of another ref, and `merge`, `branch create --from`, `sync seal` and `archive`/`bundle import --adopt` into a current branch that is not the stopped run's ref, refuse before writing anything, naming the command to run first (*a switch of `<ref>` stopped part-way; run … to finish it first, then run this command again*), and so do `checkout --patch-materialize` and `--snapshot-materialize` over a stopped switch of the same ref. The command the marker names, and a switch or `-delete` checkout of its ref, work as before.
- **The ref a stopped run was writing could be closed or moved under it.** `branch close` of it left the stopped switch unable to finish (*closed*). A `merge` into it left the switch and both checkouts refusing, or, after a stopped checkout, let the switch finish over a file the merge removes, which the next commit recorded. **Now** `branch close` of that ref, and `merge`, `sync seal` and `rollback-draft --append-inverse` onto it, refuse until the stopped run is finished, naming the command that finishes it.
- **A switch killed while writing the current branch under its own marker** (the current branch had no published history) could not be finished by running it again: the command `commit` named refused too. It now finishes.
- `doctor`'s own message about an unusable `.prikk/current-branch` no longer says that `prikk doctor` names the way out.
- **A bad commit already sealed is not undone by this release.**

### Fixed — a killed `trust import` left a journal that nothing reported and another file's import refused without a way out

External review 065. `verify` and `doctor` read each of the three states a kill leaves as healthy. **`doctor` now reports them**, with the two ways on, and the refusal of another file names them too (see Output changes). `doctor` repairs nothing here, and `verify` is unchanged.

### Fixed — `trust maintainer list` refused in a repository whose current branch was closed or unusable, so the adopted set could not be listed

**Shipped in 0.61.0 and 0.62.0** (format 9; format 10 would have met the same). The `for a statement:` line read the current branch's tip, and a current branch that was closed, or a `.prikk/current-branch` that was empty, unusable or naming a branch that does not exist, refused the whole list: in a key compromise the key that closed the branch can be the one being retired. **The list now answers**: keys, chain and trust tip as always, and only that line says no statement can be made there and why (see Output changes). No other branch's block is offered in its place. The same holds where the current branch cannot be read because the refs are damaged: the list answers and that line carries the damage's sentence; `verify` and `doctor` report the damage as before. Format 6, 7 and 8 repositories were not affected. **And** where the current branch had no block yet but another branch had one, the line said that no branch has one; it now says it is the current branch that has none.

### Fixed — a lock held by a running process was answered with advice to unlock it

The `lock conflict` sentence for a holder that appears to be running named `prikk unlock`, which refuses such a holder. **It now says to wait for the process to finish.** A holder that is gone is named `prikk unlock`, as before.

### Changed — the publication gate refuses a command substitution in a release workflow's step, and the Linux remap step is one named script

0.59.0's review found that `release-build.yml`'s "Remap build paths (Linux)" step, `echo "RUSTFLAGS=$(python3 scripts/reproducible_rustflags.py)" >> "$GITHUB_ENV"`, could run any command inside its `$(…)` and the publication gate stayed valid: the scan reads a command's head, and for an `echo` never its arguments. **Measured (0.63.0):** `$(…)`, `${X:-$(…)}`, `$((…))` and the same in a `run: |` block were accepted in that step; a backtick, `eval`, `source`, `.`, `bash file` and another script were already refused. **Now** a `$(…)` or a backtick in any step of `release.yml` or a workflow it calls is a finding naming the file, the step and the construct (`command-substitution-in-release-step:<file>:<step>:<construct>`), and the step is `python3 scripts/reproducible_rustflags.py --github-env`, which appends the same `RUSTFLAGS=<flags>` line to `$GITHUB_ENV` itself and which the gate pins to that exact command line. The printing form (`RUSTFLAGS="$(python3 scripts/reproducible_rustflags.py)" cargo build …`, the release notes' appendix) is unchanged. **A `shell:` key anywhere in those workflows is a finding too** (`shell-key-in-release-workflow:<file>:<step or job>`): the scan reads a `run:` as the runner's default shell, so another shell is a language it does not read, and a custom `shell:` is itself a command line it never sees; none of the five uses one. The Windows package step's `$((Get-FileHash …).Hash.ToLower())` is a pinned exact line, not an `echo`, and stays: a changed substitution there is refused. **The check reads the commands a step runs, not what a step leaves for a later one:** a file one step writes and a later step runs (a wrapper named in `env: RUSTC_WRAPPER` or `BASH_ENV`) is not seen. **A workflow holding a `run` key the parse does not read is refused**, in every workflow the gate governs (`unparseable-procedure:<file>:unread-yaml-run-key`): a step written as a flow sequence, `steps: [ { run: … } ]`, or a whole job as one flow mapping, was never read by the allowlist, so a `curl … | sh` in one passed. **That was true of a flow-sequence step before 0.63.0.** One reading of a key now serves the parse and the `shell:` check, so `shell :` and `"shell" :` are the `shell` key. **A key in a governed workflow is written plainly, or quoted without an escape; an escaped (`"\x72un"`), explicit (`? run`) or alias (`*k :`) key is refused** (`unparseable-procedure:<file>:unsupported-yaml-key-form`), every key and not only `run` and `shell`: the parse refuses what it does not model instead of modelling each spelling of a key. No shipped byte changes; the release-build rehearsal is the check that the build's `rustflags:` line is the same.

### Added — the trust chain's anchor (repository format 10)

**A second witness of the trust chain, outside `.prikk/trust/`** (RFC 172 §11). Through 0.62.0 a chain and its witness lost, cut or restored together read as a repository that never had them, and a key the chain had retired was adopted again without a word. **At format 10 that is `PRIKK-TRUST-CHAIN-BROKEN`.** A new repository is format 10; `prikk format upgrade` moves an older one, and restores a lost marker as 10 where the anchor is there. Bundles and archives do not change. What it does not catch is in Upgrading above and in `trust-threat-model.md`.

## 0.62.0 — 2026-12-02

### Upgrading

- **A server that replaces a repository by a fresh stage can make the stage at the live repository's format** (new in 0.62.0; planeter). From 0.61.0 `init` makes format 9, so every delivery to a format-8 repository moved it to format 9 silently, and the server's prikk could no longer be rolled back to 0.60.0. **Now:** `prikk format show --format json` on the live repository says its format; `prikk init --repository-format <that format>` makes the stage at it (**8 is byte for byte what 0.60.0's `init` makes**: every file under `.prikk` and every mode, measured against the published binary); `trust import` keeps to the stage's format (a file with no chain imports into any format; one with a chain into a format-8 stage is refused, `chain-needs-upgrade`); `archive import --adopt` as before. **The operator, by `prikk format upgrade`, not a write, decides when a repository can no longer be opened by an older prikk.** Without the flag `init` makes format 9, as in 0.61.0; `setup` always does. **`prikk format show` is the supported way to read a repository's format** (do not read `.prikk/FORMAT`). **An archive's or a bundle's declared format is its artifact format, not the repository's:** a format-9 repository's artifacts declare 8, so a declared format read from an artifact does not say what `format show` says of a repository.

### Output changes

- **`prikk init [path] [--repository-format 8|9] [--format json]`** (0.62.0). **`--repository-format`** is the format of the repository made: 8, the previous format, or 9. **Any other value is a usage error** (exit `2`, `init --repository-format takes 8 or 9, not "7"`). It is not `--format`, which on every command with a JSON form means `--format json`. **An existing repository keeps its format**: the same flag is the no-op `init` over a repository always was; **a different one is refused** (exit `1`, **`refusal-v1` id `repository-format-mismatch`**, `command` `init`) **before anything is written**, naming the repository's format, and for 9 over 8 `prikk format upgrade`, for 8 over 9 that no command moves a repository to an older format. **`init --format json` is new**: it prints **`init-v1`** (`{"schema_version": "init-v1", "format": N}`) instead of the text line, and prints the `refusal-v1` above (and `init`'s other refusals) as a document. A killed `init --repository-format 8` leaves what a killed `init` always left; its `FORMAT.tmp.*` holding a prefix of `8\n` is a killed `init`'s, not a lost marker, and `verify` counts it and `doctor --remove-stale-temps` clears it.
- **`prikk format show [path] [--format json]` is new** (0.62.0): the repository's format, **read-only** (no `verify`, no lock, no write). Text `repository format: 8`; JSON **`format-show-v1`** `{"format": N, "current": 9}` (`current` is this prikk's format, so a script can decide without knowing which prikk it runs). It refuses what every reader refuses, with the same `refusal-v1` ids: a lost or damaged marker, a number this prikk does not read, no repository. Its `refusal-v1` `command` is `format-show`.
- **`init` and `format show` argument errors** (0.62.0; exit `2` unless noted; measured against 0.61.0's binary): **`prikk init -x`** (an argument that starts with `-` that `init` does not know) was read as a path and ended `error: i/o error: No such file or directory (os error 2)`, exit `1`; it is now `error: unknown init argument: -x`, exit `2` (a path that starts with `-` is `./-x`). `prikk init --format json` was `error: unknown init argument: json`; it is `init-v1` (above), and `--format yaml` is `error: init --format does not support "yaml"`. **`prikk format`** with no subcommand says `format requires a subcommand: \`prikk format upgrade [path]\` or \`prikk format show [path] [--format json]\`` (it named `upgrade` alone). **`prikk format show`**, which 0.61.0 answered with that same subcommand error, refuses `-x` (`unknown format show argument: -x`), a second path (`format show accepts at most one path`), `--format yaml` (`format show --format does not support "yaml"`) and a bare `--format` (`format show --format requires a value`).
- **`prikk --help`:** `init`'s line names the flag and its values, `format`'s lists `show`, and the top-level summary of `format` reads *Show or upgrade the repository format*.

### Added — `RepositoryLayout::init_at_format` (library)

- **`RepositoryLayout::init_at_format(root, format: u32)`** in `prikk-store` makes a repository at format 8 or 9 and refuses any other number (`PrikkError::Precondition`, nothing created); **`RepositoryLayout::init`** is unchanged in signature and means format 9. Over an existing repository of another format `init_at_format` refuses with the `Refusal` id `repository-format-mismatch`, before it writes. **No public name is removed or changed in any crate** (the root exports of `prikk-store`, `prikk-crypto`, `prikk-error`, `prikk-hash`, `prikk-object`, `prikk-replay` and `prikk-ffi` are the same as 0.61.0's, `init_at_format` being a method on a type already exported), and no struct gains a public field. The Rust API of these crates carries no stability promise in v0 (`release-compatibility.md`).

## 0.61.0 — 2026-12-02

### Upgrading

- **A new repository is format 9, and `prikk format upgrade` moves a format-6, 7 or 8 one to it by writing the marker** (new in 0.61.0: the trust chain, RFC 172 §3A). **Who refuses whom:**
  - **0.60.0 and earlier refuse a format-9 repository at open**, uniformly, with `unsupported format version: 9` (measured on the published 0.60.0, as 0.56.0 and earlier refuse format 8). An existing repository moves only by `prikk format upgrade`, never by itself, so **a server's prikk can be rolled back until a repository is upgraded** (or was made by 0.61.0 or later); the upgrade is one-way.
  - **A format-9 repository's bundles and archives declare format 8**, so every receiver that knows format 8, 0.60.0 included, imports them (measured: the published 0.60.0 imports both). Format 9 adds only the trust chain, which never travels; no artifact adopts a key, a transition or a retirement.
  - **`format upgrade` writes the marker and the replay-verified cache its `verify` writes (`.prikk/cache/replay-verified-blocks.v1`, which carries the version and which `verify` rebuilds), and nothing else: no chain and no container**; the chain begins with the first `trust maintainer add` or `remove` after it. In a format-6, 7 or 8 repository those write what they always wrote.
  - **A format-9 repository's `trust maintainer add` and `remove` append a chain record** instead of a policy snapshot, **with the same arguments, exit codes and output, and they never read a seed**; the policy and key containers keep the root epoch. An archive from a repository with a chain carries, in its inert trust sections, the set the chain derives.
  - The sentences that name the upgrade now say the repository moves to **format 9**: the refusal to author a non-ASCII path in an older format, the refusal of an artifact that needs it, the lost-marker sentence (*"writes format 9 (prikk before 0.61.0 does not open format 9)"*), and `format upgrade`'s own note (*"prikk 0.60.0 and earlier refuse a format-9 repository at open"*).
- **If you use `prikk-store` (or `prikk-crypto`, `prikk-error`) as a library:** `RepositoryFormat` has a new variant, `V9` (it is not `#[non_exhaustive]`, so an exhaustive `match` needs an arm; `has_trust_chain()` is new), and `FormatUpgradeOutcome::Upgraded { to }` is `9`. `add_trusted_maintainer` records a chain transition in a format-9 repository; **`add_trusted_maintainer_at_setup`** is the root-epoch adoption `prikk setup` uses; `trust_chain_view` and the `TrustChainView`, `TransitionView` and `PointRefView` types read the chain. `WayOut::TrustChain` and the `trust-chain` kind are new. `prikk-crypto` has a known-answer test but no API change.
- **If you use `prikk-store` as a library (retire and rotate):** `MaintainerTrustPolicy` has a new field, **`retired: Vec<RetiredAdoption>`** (a struct literal needs it; `RetiredAdoption` carries the retired key's `key_id`, `public_key` and the record's `seq`), and **`counting_key`** decides whether a key's signature counts on an object (an adopted key's always, a retired key's only where its point reaches the object). New: `retire_trusted_maintainer`, `rotate_trusted_maintainer` (each one unsigned chain record; `RecordedTransition`), `plan_departure` (`Departure`, `DeparturePlan`), `WayOut::SignedAfterRetirement`, and `TransitionAction::Retire` has an optional **`reason`** (`MAX_REASON_BYTES`, `check_reason`). `TransitionView` and `trust_chain_view` gain `reason`. **Nothing here changes what a 0.60.0 binary can open or import**: a format-9 repository's artifacts still declare format 8.
- **If you use `prikk-store` as a library (statements):** new `StatementFile` (`sign`, `encode`, `decode`, `to_record`), `apply_statement` and `AppliedStatement`, and `RefusalKind::Named { id }` in `prikk-error` (a refusal whose `refusal-v1` id the raise site names; `RefusalKind` is `#[non_exhaustive]`). `TransitionAction`, `TrustPoint`, `PointRef`, `Signing` and `Statement` are exported. **No format step.**
- **If you use `prikk-store` as a library (the trust record):** new `TrustRecordFile` (`encode`, `decode`), `export_trust_record`, `import_trust_record`, `ImportedTrust` and `ImportedKey`. **No format step.**
- **If you read `RepositoryVerification`:** `object_temp_paths` is gone (nothing has written an object temporary since format 3) and `temp_files: TempFindings` (`stale`, `unjudgeable`; `TempFile`, `TempUnjudgeable`; `TempFile` and `TempFindings` are `#[non_exhaustive]`) is new; new too: `remove_stale_temps`, `plan_remove_stale_temps` and their report types, `WayOut::StaleTemps` and `UnjudgeableTemps`. A temporary file's name carries a writer token where the platform has a machine identity.
- **If you call `prikk-store`'s `add_trusted_maintainer`, or run `prikk trust maintainer add`:** it now refuses two things it used to store, before anything is written: **a key id of the derived shape** (`ed25519-` and 16 lowercase hex digits) **that is not the key's own**, and **a public key that can verify nothing** (not an Ed25519 point, or a small-order key). **Every other label is still accepted** (`legacy-maintainer`, `author`, `maintainer`, any name not of that shape). A repository that already binds such an id or key keeps verifying exactly as before. New in the library: `prikk-crypto`'s `public_key_defect`, `PublicKeyDefect`, `derived_key_id` and `has_derived_key_id_shape`; `prikk-store`'s `BindingDefect`, `binding_defect` and `refuse_a_misleading_binding`; two new kinds of the `#[non_exhaustive]` `prikk_error::RefusalKind` (`MaintainerKeyIdNotTheKeys`, `MaintainerPublicKeyUnusable`).

### Output changes

- **`trust maintainer list` shows the chain, the trust tip and what a statement is made from** (format 9 only; a format-6, 7 or 8 list is unchanged). After the adopted keys: `trust chain, N transition(s), oldest first:` (or `trust chain: no transitions yet`), one line per record, `<seq>. <action> <key id>  unsigned` (or `signed by <id>`, which no command writes yet), then **`trust tip: <hash>`** and **`for a statement: --trust-tip <hash> --in-history <tip block>`** (a repository with no block says a statement cannot be made there yet). **It reads no seed.** **`trust-list-v1` gains, always present, `trust_tip`, `chain[]` (empty with no chain; each `{seq, action, key_id, to, public_key, point, signed_by, statement}`) and `for_a_statement` (`{trust_tip, in_history}`)**; additive within the schema, rows on the [JSON page](docs/src/reference/json.md).
- **`verify` has two new blocking findings, silent while the chain is whole:** `PRIKK-TRUST-CHAIN-BROKEN` (a record that does not decode, does not link or cannot apply) and `PRIKK-TRUST-TRANSITION-INVALID` (a signature that does not verify against the key adopted at that point). They appear in `publication_trust_issues[]`, carry the new way out **`trust-chain`** (`manual`; it names the sound-copy sequence, because nothing repairs a chain automatically: that would change what is trusted), and are one `doctor` error each. **An unsigned transition is never a warning.** A torn tail is `trailing partial trust chain bytes: N` and a warning (`PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL`), named only when there is one; **`prikk doctor --repair-tails` now covers the chain as the eleventh file** (and `--repair-tails` prints one more line). Every reader and writer of the adopted set refuses over a damaged chain, writing nothing.
- **`prikk trust maintainer retire` and `rotate` are new** (0.61.0; format 9 only: in a format-6, 7 or 8 repository both refuse, naming `prikk format upgrade`, and write nothing). Each appends **one unsigned chain record and never reads a seed**. `retire --key-id K [--at REF=BLOCK ...] [--reason TEXT] [--plan-only]` ends K's authority from a point: with no `--at` the point is every local ref's current tip, **so nothing already in the repository stops verifying**; `--at` counts from an earlier block of a ref (a block that was never its tip is refused, naming `prikk log --ref`), and then **work K signed after it stops verifying for good**. `rotate --from K1 --to K2 --public-key HEX [--at ...]` retires K1 and adopts K2 in one record. A key that is not adopted, a retired key adopted again, and the last adopted key are refused; a repeat after a kill writes nothing. `trust maintainer list` shows the record (`retire K (reason: ...)`), and `trust-list-v1`'s `chain[]` gains **`reason`**, always present (`null` for every action but a `retire` that gave one); `point` is the retirement's refs, each `{ref, tip_block, tip_ref_state}`.
- **A trust chain file that is lost or cut is no longer silent while its witness survives: the chain has a witness** (0.61.0; external review 064). Deleting `trust/transitions.container`, or cutting it at a record boundary, used to make every reader fall back to the root epoch with `verify` and `doctor` exiting 0 and saying nothing, and **a key the chain had retired, which the root epoch still held, was adopted again**. **After each chain append, `prikk` now appends the chain's new length and trust tip to `.prikk/trust/witness.container`** (outside the chain file). **`PRIKK-TRUST-CHAIN-BROKEN`** is now also a chain file that is missing while its witness is not, one shorter than its witness, one whose record at a recorded length is another, and one **more than one record ahead** of its witness; every reader and writer of the adopted set refuses (the retired key is not adopted), `verify` and `doctor` fail, and the way out is the sound-copy sequence. **A chain one record ahead is accepted** (a kill between the two appends), and the next writer completes the witness first. A torn witness tail is a torn tail: writers refuse naming `prikk doctor --repair-tails`, which truncates it (`verify`'s tails row, `--repair-tails`'s report and the recovery log gain `trust witness`; a whole one prints nothing). `trust import` writes the witness, and a stage whose chain disagrees with its witness is refused before anything is written. **What it does not catch:** **the chain file and its witness lost or cut together** (both are new in this release and sit side by side in `trust/`; a restore from an old backup, or a tool that skips files it does not know, loses them as a pair: the set then falls back to the root epoch, silently, as it did before the witness, and a key the chain had retired can be adopted again), and **someone who rewrites the chain and the witness consistently**, RFC 172 §3A's self-attesting case (the threat model says both). The answer that would catch the pair is an anchor that travels with history (a sealed block that names the trust tip it was sealed under, so a chain shorter than what history has seen is broken); it needs a format step, and this release does not have it. The new file is created by the first chain append, never at `init` or `format upgrade`; format 9 is unreleased, so there is no repository to migrate.
- **`verify` has a third trust finding, `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`** (blocking, in `publication_trust_issues[]`): an object a local ref reaches is signed by a key that was retired, and the retirement's point does not reach it. It names the key, the transition and point, and the object; its way out is **`signed-after-retirement`** (`manual`): the sound-copy sequence from the point, which names the commands (a new repository from the history up to the point, the later work written again under an adopted key). `doctor` reports it with the same way out, and a `merge` that meets such a block refuses with it. **On history only `remotes/` reaches, the same signature is `received_unadopted[]` information (exit 0)**, as for an unadopted key. What counts: a block through every parent of a recorded tip, a ref-state or ref-update up to the recorded one, a tag the point lists; nothing after, a rollback record included.
- **`trust maintainer retire --plan-only` and `remove --plan-only` print what would stop verifying, by object kind** (`block`, `ref-state`, `tag`, `ref-update`) **and every ref that holds it**, and write nothing: `plan: removing K (its signatures never count) stops N object(s) verifying, by kind:` then one `kind: n` line each and `refs that hold them: ...`, or `plan: retiring K from the current tips stops nothing verifying`. The plan is the verdict `verify` gives afterwards, by kind. `remove --plan-only` of an id that is not adopted says `maintainer key was not trusted: <id>`, as `remove` does.
- **`prikk trust statement` and `prikk trust apply` are new** (0.61.0; RFC 172 §3B; format 9 for `apply`). `trust statement add|remove|retire|rotate … --trust-tip HASH --in-history BLOCK --out FILE` signs one trust change with the local maintainer seed and **opens no repository**; **`--in-history` is required** (exit 2 without it), and a retire or rotate takes its point as `--at <ref>=<block>:<ref-state>`. It prints the coverage sentence (*applies where the trust record is this one and a local branch or tag holds block B: this repository and its copies*). `trust apply FILE [--format json]` **reads no seed**, checks (in order, all before the first write: format 9, the file decodes, its signer is adopted now and its signature verifies, its trust tip is this repository's, a local branch or tag holds its block, the action is valid now) and appends one signed record; a repeat after a kill writes nothing. **`trust-apply-v1`** (`applied`, `action`, `key_id`, `to`, `signed_by`, `in_history`, `seq`, `transitions_before`, `trust_tip_before`, `trust_tip_after`, `adopted_before[]`, `adopted_after[]`) and the `refusal-v1` ids **`chain-needs-upgrade`, `statement-signer-not-adopted`, `statement-signature-invalid`, `statement-trust-tip-mismatch`, `block-not-in-history`, `statement-action-invalid`** (and `input-undecodable` for a file that is not a statement). `trust maintainer list` shows a signed record as `signed by <id> (block <block>, trust tip <tip>)`; `trust-list-v1`'s `chain[].statement` carries `trust_tip` and `in_history`. **`trust maintainer retire --plan-only` prints a `for a statement: --at <ref>=<block>:<ref-state> …` line.**
- **A damaged format marker is a lost one, and `prikk format upgrade` restores it** (0.61.0; inklkunn). A `.prikk/FORMAT` that is present and is not a well-formed number (`x`, ` 8`, `8\r`, bytes that are not UTF-8) **or is a number this version reads without its newline** (`8`, which said `unsupported format version: 8`, telling an operator to upgrade prikk when the marker was what was damaged) now says `the repository format marker .prikk/FORMAT holds "8", which is not a well-formed format marker (one of 6, 7, 8 or 9 followed by a newline)`, **quoting the marker's bytes as they are, escaped and untrimmed** (`8` and `8\n\n` print differently), **and then the way out**: that `prikk format upgrade` verifies the repository and writes format 9 (the number it held is not known, and a prikk older than 0.61.0 does not open format 9), or that a sound copy is restored (the sound-copy sequence the lost-marker sentence names); its `refusal-v1` is `damaged-repository`. **`prikk format upgrade` restores it as it restores an absent or empty marker:** the writer lock, `prikk verify` must pass (else nothing is written), the current format written through a temporary file and a rename, no earlier number claimed; **its outcome line reads `repository format: the format marker was lost or damaged; the number it held is not known, and the repository is now format 9`** (it read `the format marker was lost; …` for an absent or empty marker, which it still restores). **A well-formed number this version does not read (`10`, `10\n`) is never touched:** it may be a newer prikk's repository, and it stays `unsupported format version: N`, `format upgrade` included. (Over a repository that holds only what an unfinished `init` leaves, a damaged marker says an `init` did not finish, and `prikk init` writes it.)
- **`prikk format upgrade`'s note says what it wrote** (0.61.0): `note: it wrote the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else; prikk 0.60.0 and earlier refuse a format-9 repository at open, and there is no downgrade`. It said `note: nothing stored was rewritten; …`, which left out the cache its `verify` writes (a cache, rebuilt by `verify`; no stored container is rewritten). The `--help` line and `release-compatibility.md` say the same.
- **`trust maintainer remove` of the last adopted key says `error: precondition not met: cannot remove the last trusted maintainer key; a repository policy must not be explicitly empty`** (0.61.0; exit `1` as before). It said `error: integrity error: …` with the same words, which read as a damaged repository when nothing was damaged (`--format json` would have printed `damaged-repository`). **The refusal has its own id, `last-maintainer-key`**, shared by `trust maintainer retire` of the last key and by `trust apply` of a statement that would remove or retire it (`trust apply --format json` prints it; `remove` and `retire` have no JSON form). It holds in format 6, 7 and 8 too.
- **`prikk trust export` and `prikk trust import` are new** (0.61.0; RFC 172 §8 item 3; planeter's fresh stage). `trust export FILE` writes the repository's whole trust record to a new file: the root epoch's policy, every key bound (a removed id stays bound), the chain's records byte for byte; it reads no seed, works for a never-upgraded and a format-9 source, and refuses a repository that never adopted a key and a torn tail. `trust import FILE [--format json]` gives it to a repository that has no trust record: the stage answers every trust question as the source does, **the same trust tip included**; every check comes before the first write; a chain needs a format-9 stage; **a repeat after a kill completes an import this file started** (the import writes a journal, `.prikk/trust/import.journal`, naming the file, before its first write and removes it after its last; the writes are ordered, so every state a kill leaves is nothing, the journal alone, the journal and a prefix of this record, or everything and the journal). **A repository that holds a record and has no journal of this file's refuses with `trust-record-exists`, a prefix of the file's record included** (every repository the file was exported from, at an earlier state): it is never imported into. It keeps an id of the derived shape that is not its key's own as it was, marked as the list marks it. **A deliberate adoption: nothing else adopts from the file** (`archive import`, `bundle import`, `sync accept` and `trust apply` refuse it). **`trust-import-v1`** (`imported`, `resumed`, `keys[]` with `key_id`, `public_key` and `state` `adopted`, `removed` or `retired`, `adopted[]`, `transitions`, `trust_tip`) and the `refusal-v1` ids **`trust-record-exists`, `imported-chain-does-not-derive`, `no-trust-record`** (with `chain-needs-upgrade` and `input-undecodable`).
- **`trust maintainer add` refuses two misleading cases, and each has a `refusal-v1` id of its own** (exit `1`, nothing written; `--format json` prints the document): **`maintainer-key-id-not-the-keys`** (a key id of the derived shape that is not the key's own; the message names the id to type, which `prikk key public` prints) and **`maintainer-public-key-unusable`** (a public key that cannot verify anything). The two existing ids, `maintainer-key-id-adopted-with-different-key` and `maintainer-key-id-bound-to-removed-key`, keep their spelling. **`setup` applies the id check to `PRIKK_MAINTAINER_KEY_ID`, before it creates anything.** **If you build a stage by re-adding each live key under the label `trust maintainer list` shows** (planeter's delivery stage), **0.61.0 refuses a fingerprint-shaped label that is not the key's own**; `trust export` and `trust import` (below) give a fresh stage the live repository's trust with every binding as it is, such a label included, marked as the list marks it.
- **`trust maintainer list` marks such a binding that an earlier prikk adopted** (and `trust-list-v1` gains `keys[].defect` and `keys[].defect_message`, always written, `null` when there is nothing to say; additive within `trust-list-v1`): a `note:` line under the key in the text, in words that say what is wrong and do not call the repository damaged.
- **`log --after <id>` with an id that is a patch or a RefState is `point-not-found`** (it was `refused`, an object-type mismatch no raise site classified), the message saying which kind of object it is, as in every other reader. **On a tag ref, an ancestor of the block the tag names** gets a sentence that says a tag names one block and has no range of entries after another (it said the block is in the history only as a parent of a merge, which is about a branch); the id stays `not-an-ancestor`, and the sentence does not name `prikk log --ref <ref> --paths`, which is for a branch.
- **`verify` and `doctor` report the temporary files an atomic replace left, and `doctor --remove-stale-temps [--plan-only] [--force]` removes them** (new in 0.61.0; run alone). A temporary is `<file>.tmp.<pid>.<writer token>.<random>` (a new name; before, `<file>.tmp.<pid>.<random>`) in `.prikk/`, `.prikk/cache/` and `.prikk/containers/`. **`verify` prints one `warning:` line per temporary whose writer is judged gone** (made on this machine, its pid not running; nothing at zero) **and one for each that cannot be judged** (an old-style name, another machine or pid namespace), and in JSON `temp_files.stale[]` and `temp_files.unjudgeable[]` (with `reason`), `warning_counts.stale_temp_files` and `unjudgeable_temp_files`, and the ways out `stale-temps` (`command`, `doctor --remove-stale-temps`, planned first) and `unjudgeable-temps` (`manual`); `doctor` gives the two kinds their own issues (`PRIKK-DOCTOR-STALE-TEMP-FILES`, `PRIKK-DOCTOR-UNJUDGEABLE-TEMP-FILES`). **A live writer's temporary is never counted or removed.** The verb saves nothing (each destination holds the real bytes) and removes the unjudgeable ones only with `--force`; **`--remove-stale-temps` without `--force` joins the machine-repair list**, with `--force` it does not. **`key status` lists a key temporary** as the user's to remove (`temporary file: <path> (…)`; `roles[].temporary_files`, additive within `key-status-v1`): no prikk command deletes key material.
- **The `object temp warnings: N` line of `verify` is gone,** and so is `PRIKK-DOCTOR-OBJECT-TEMP-DEBRIS`: a class nothing has written since format 3, with a recommendation nobody could act on. **`warning_counts.object_temp_files` stays in `verify-report-v1` at `0`** (a key a 0.60.0 reader may read is not removed from `-v1`).

### Changed — a Linux `.build-info.txt` labels the system's `cc` and `ld` as the system's and records the binary's own `.comment` lines, and the Release page says so

**Not a change to a binary or to `prikk`.** The 0.60.0 `x86_64` asset was linked by rustc's bundled `rust-lld` (`readelf -p .comment prikk`: `Linker: LLD 23.1.5`) while its `.build-info.txt` recorded the runner's GNU `ld`, and the Release page said the recorded `cc` and `ld` *linked the binary* (the 0.60.0 page was corrected in place). From this release the release job writes `system-cc:` and `system-ld:` before the two `--version` outputs and `binary-comment:` before `readelf -p .comment` of the file it ships (its compiler and, where it names one, its linker); the page's sentence names those three labels and says the system's `ld` is not always the linker that linked the binary; a test holds the sentence to the workflow's lines. Nothing else in the build-info moves (`runner-image:` and `second-build:` read as before).

### Fixed — `block_is_in_ref_history` answered `true` for a block the repository never held

`prikk-store`'s `block_is_in_ref_history` compared a block's id before it read the block, so a block that a held block names as a parent, but that the repository does not hold, was reported as in the ref's history. It now reads the target first: a block the repository does not hold is `Ok(false)`, and a held block beyond a parent the walk cannot read is still an error, never `false`. (`log --after` was not affected on a repository that holds its history; the function is part of the library, and RFC 172's `--in-history` is to use it.)

## 0.60.0 — 2026-11-30

### Security

- **`RUSTSEC-2026-0620`, `curve25519-dalek` 5.0.0 (the signature library under `prikk-crypto`): a prikk built from source with the library's AVX-512 backend selected could read a valid signature as invalid.** **Affected:** 0.20.0 to 0.59.0 (they lock 5.0.0) when built with `--cfg curve25519_dalek_backend="avx512"`, or with `target_feature=+avx512ifma,+avx512vl` (`-C target-cpu=native` on such a machine), and run on a CPU that has them; 0.2.0 to 0.19.x (4.1.3) only when built on nightly and run on such a CPU. **The effect** is the advisory's worst case: a valid signature under an attacker-chosen public key appears invalid, so a refusal that should not happen; it names no signature accepted that should not be. **The published release assets of every version are not affected:** their build flags select no target CPU features. **What to do:** upgrade to 0.60.0 (it locks 5.1.0), or rebuild without those flags. See the Fixed entry below.

### Upgrading

- **If a script reads exit codes:** `log --ref <value>` and `worktree-status --ref <value>` with a value that is neither a ref name nor a block id now exit **`2`** with nothing on stdout (it was `1`); `verify` exits **`0`** (it was `1`) when the only finding is received history, reachable only from `remotes/`, whose MAINTAINER signatures are all by keys you have not adopted, and it reports that history as information (`received_unadopted[]` in JSON): read that array where you read exit `1` for "the received history is not trusted yet", and adopt the key with `prikk trust maintainer add` as before; `ref complete <ref> --plan-only` exits **`0`** without a maintainer seed (it was `1`). A script that tests only for non-zero is unaffected by the first.
- **If you match on `prikk_error::PrikkError`:** `LockConflict` is now a struct variant, `LockConflict { message, holder_pid }` (it was `LockConflict(String)`), so a `LockConflict(_)` match no longer compiles and is found by the compiler. `holder_pid` is the pid the lock judge read from the holder's lock, when it read one; build one without it with the new `PrikkError::lock_conflict(message)`. `Display` is unchanged. New, additive (the enum is `#[non_exhaustive]`): the variant `Refusal { kind, message }` and the enum `RefusalKind` (`NotARepository`, `PointNotFound`, `ObjectNotFound`, `LockConflict { holder_pid }`, `InterruptedPublication { ref_name }`), which `prikk` reads to choose a `refusal-v1` id; `Display` is `Precondition`'s. `PrikkError::Io`'s `kind` is now `Some(NotFound)` for a directory entry that vanished while a directory was listed (it was `None`).
- **If you call the `prikk-store` library, two structs gain a public field and are not `#[non_exhaustive]`, so a struct literal of either must name it:** `RefHistory` gains `truncated: bool` (`load_ref_history` and `load_received_ref_history` set it) and `DoctorIssue` gains `repair: Option<WayOutRepair>`. `DoctorIssue::error`, `::warning` and `::info` keep 0.59.0's signature (`recommendation: impl Into<String>`; a caller's sentence is typed as no repair); the typed advice of this crate's own sites goes through crate-internal constructors, so no type that cannot be named appears in a public signature. `PathReadError` gains `size: Option<u64>` (the file's size when the refusal is `over-max-bytes`), `ShowPatch`, `QueuedPatchEntry` and `PendingPatchEntry` gain `author: Option<PatchAuthor>`, and `RepositoryVerification` gains `received_unadopted` and the methods `warning_counts` and `trailing_partial_containers`; all of those are `#[non_exhaustive]`, so a published value is only ever read and nothing breaks. The point resolver's `object <id> is a <type>, not a block` is now a `PrikkError::Refusal` of kind `PointNotFound` (it was a `Precondition`; `Display` is the same).
- **If you call the `prikk-store` library, new and additive:** `WayOut::kind_id` and `::repair` and the types `WayOutRepair` and `RepairAction`; `is_machine_repair` (accepts the four `doctor` repairs); `ReceivedUnadopted`; `load_history_operations` and `LogOperation`; `recognizing_claims` and `RecognizingClaim`; `load_ref_history_after`, `HistoryAfter`, and **`block_is_in_ref_history` with the type `LocalRefName`** (a local ref's name: it refuses every `remotes/` name, and the function takes no other type; it answers whether a block is the ref's tip block or an ancestor of it through any parent, a merge's second parent included); `MergePlanRow`, `MERGE_PLAN_ROWS`, `merge_outcome_id` and `merge_operation_kind_id` (the one table `merge-plan`'s status, action and JSON ids are read from); `PatchAuthor`, `patch_author` and `patch_authors`; `LOCK_KINDS`, `HeldLock::kind_id` and `::path_in_repository`, `PidLiveness::id`, `LivenessReason::id` and `::ALL`.

### Output changes

- **Every command with a JSON form now prints a `refusal-v1` document on stdout when it refuses** (exit `1`, the prose still on stderr, a usage error still exit `2` with nothing on stdout): `status`, `worktree-status`, `log`, `show`, `diff`, `tree`, `checkout --patch-plan`, `branch`, `tag`, `key status`, `sync pending`, `verify`, `trust maintainer list|add|check`, `archive export|import|verify` and `bundle import|preview`, besides the `extract`, `cat`, `bundle import`, `archive import` and `trust maintainer add` that printed one before (their documents are unchanged). One place prints it, and only when nothing else was written to stdout, so a report that exits `1` is never followed by a second document. New ids: `not-a-repository`, `point-not-found`, `object-not-found`, `lock-conflict`, `interrupted-publication`, `input-not-found`, `input-undecodable`, and `destination-exists` for `archive export`; **`refused` is the fallback for a refusal no raise site classified.**
- **`refusal-v1` gains a last field, `details`:** always written, `null` unless the id defines an object (the same document with one more key at the end, an addition within `refusal-v1`). The objects: the claim ids carry `claim_id` (`claim-parent-not-sealed` also `claim_parent_block_id`; `claim-chain-shared-block` the `target_block_id` and its `candidates`; `claim-chain-cycle` its `claim_ids`); `lock-conflict` carries `holder_pid` when the lock judge read the holder's pid; `interrupted-publication` is an object, with `ref_name` when the state names a ref; `over-max-bytes` carries `size` and `max_bytes` for `cat` and `total_bytes` and `max_bytes` for `extract`. An id that defines an object always prints one. See "`details`, per id" in the command reference.
- **Two exit codes move, and one rule holds for every reader:** `log --ref <value>` and `worktree-status --ref <value>` with a value that is neither a ref name nor a block id (`nothex`) are now a usage error, **exit `2` with nothing on stdout** (it was exit `1` with `invalid name: nothex is not a point this command reads: …` for `log` and `invalid name: ref nothex is not a local branch ref; expected heads/<name>` for `worktree-status`, and nothing on stdout in either format), with the sentence `diff`, `tree`, `cat`, `extract` and `checkout` already gave (now one function). **A well-formed point that names nothing the reader can read at is `point-not-found` in every reader,** exit `1`: for `log`, `worktree-status`, `diff`, `tree` and `checkout` that now includes a block id of another kind (it was `refused`), and for `log` and `worktree-status` a block id where a branch is needed (it was `refused`); `extract` and `cat` said so already. The message still says which cause.
- **A loser of two concurrent `init`s says what happened:** where it printed `i/o error: File exists (os error 17)`, it now says another `prikk init` was creating the repository and to run `prikk init` again, which finishes it (id `concurrent-init`; a loser that printed `i/o error: directory entry disappeared: FORMAT.tmp.…` gets the same sentence; `init` has no JSON form, so it is on the error only). Exit code `1` as before. **`init`'s refusal over a lost marker gives both branches:** a loser that finds no marker over a state that is not a killed `init`'s (another `init` is still creating the repository) used to say only that the marker is lost and to run `format upgrade` or restore a copy; it now says *if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is,* and then the same way out as before. Every other command's sentence for a lost marker is unchanged. An entry that vanishes while `init` lists the directory (the other `init` renamed its marker's temporary) now has the `i/o` kind `NotFound` in the store.
- **A new reference page, [JSON output](docs/src/reference/json.md), is the contract for every `--format json` document:** one section per schema (28), and for each field its path, type, presence (P always present, N present and nullable, A absent by a stated rule, with the rule in words), the values of an enum-like field with its set closed or open, and the release that added it; the exit-code promise (0 the answer, 1 a refusal or a "no" report, 2 a usage error with nothing on stdout; a signal or a wrapper's timeout is outside it); the ids of `refusal-v1`, the objects of `details`, the ids whose refusal leaves the store as it was, and where `refused` can appear. A test (`j1d_conformance`) runs every form on real repositories and fails when the page and the binary disagree. **No id changed for a command that already printed `refusal-v1`, with one exception:** `bundle import` meeting a held lock said `refused` and now says `lock-conflict` (J-3a: the id planeter matches on; `sync accept` printed no document before, so it has no earlier id to change). The 94 cases run before and after the seam show no other.
- **`verify --format json` gains six fields, always written (additive within `verify-report-v1`):** `ref_publication_issues[]` (`code`, `ref_name`, `message`, `blocking`; **a publication in flight is `blocking: false`**, `verdict.ok` stays true and the exit code stays `0`, as before); `message` on each `publication_trust_issues[]` item (the array keeps its meaning: every item blocks); `ways_out[]` (`kind`, `message`, and a typed `repair`: `action` one of `command`, `sound-copy`, `wait`, `manual`, `argv` that is `prikk`'s arguments only, `plan_first`); `warning_counts` (18 integers, one per kind of warning line the text prints); `trailing_partial_bytes[]` (`container`, `bytes`); and `unreached_withheld`. `prikk` never runs a repair, `argv` names no repository (run it in the one whose report it is), a ref name enters it only past `prikk`'s rule for its kind of ref, and neither adopting a key nor `seal` is ever offered as an `argv`.
- **`verify` no longer fails on received history signed by a key you have not adopted** (RFC 172 §3D). An object that only `remotes/` refs reach, whose every MAINTAINER signature is by an unadopted key, was a `publication-trust` failure (exit `1`, an item of `publication_trust_issues[]`); it is now information: `received history signed by <key>, which this repository has not adopted, is not verified`, with the line that adopts the key, exit `0` when it is the only finding. **`verify --format json` gains `received_unadopted[]`** (`code`, `key_id`, `message`, `object_id`, `object_type`; always written, empty when none; additive within `verify-report-v1`; no `repair` and no `argv`, adopting a key is a person's decision). **Anything a local ref reaches stays a failure, exactly as before** (a branch or a tag at the block), and so does an object with no MAINTAINER signature or one signed by an adopted key that does not verify. `doctor` classifies it the same way (an `info`), and **`prikk format upgrade` no longer refuses a repository whose only trust finding is such history**. The text prints the finding (`received history signed by unadopted keys: N` and one line each) only when there is one, so a repository with none reads the text it always read. The `bundle import` and `archive import` notes no longer say `verify` will fail.
- **`log --format json` gains `truncated`, and `log` gains `--paths`** (RFC 174 §4.7, §4.8; additive within `log-report-v1`). **`truncated`** is always written, `true` exactly when the ref's history holds more blocks than were listed (`--limit`); a history of exactly `--limit` blocks is `false`. **`--paths`** adds to each listed block `operations[]`, `{patch_id, kind, paths[]}` with the `kind` and `paths` `show` prints for the same operation and no content, from one replay for the whole listing (about 53 ms for 2,000 blocks of one-line edits on a release build, 51 to 74 ms over fourteen runs, against 37 to 39 ms without the flag; one `show` per block took 13.4 to 13.6 s here, 35 s with 0.59.0's binary). **`operations` is present exactly when `--paths` was given and the block has one starting state, and never `null`**: a block with none has no key (its `kind` says why, and `show` refuses it too). Text: `--paths` adds one `operation <patch id>: <kind>: <path>` line per operation. **Without `--paths`, `log` has no `operations` and prints what it printed, plus `truncated` and the `recognized_by` of the entry below** (in the text, a line only for a block some held claim recognizes). **`log --paths` on a received ref (`remotes/…`) refuses** (`refused`; the message names `prikk show <block>`, which reads one block of it), and the page's list of where `refused` can appear gains it.
- **`log --after <block-id>`** (RFC 174 Amendment 1 item 3): lists the blocks after the named one, newest first, up to the ref's tip (not the named block; `truncated` is about that range). With `--paths` the walk starts from the named block's state (its nearest checkpoint), so an increment costs 14 to 19 ms on a 2,000-block history, whether it holds 1 or 100 blocks. **Refusals:** a block the repository does not hold is `point-not-found`; **`not-an-ancestor` is a new id**: a block the ref's own listing does not contain (a block of another branch, or one in the ref's history only as a merge's parent), its message naming `prikk log --ref <ref> --paths`, which builds the index from the root; a received ref is refused (`refused`). Without `--after`, `log` is unchanged. The page's list of ids and of where `refused` can appear gain them.
- **`log` and `show <block>` say who first sealed a block** (RFC 172 §3E): one text line, `recognized by <key id> (<outcome>)`, for each held recognition claim that recognizes the block; and `recognized_by[]` in JSON, on each `log-report-v1` block and at the top of `show-report-v1`: `{claim_id, signature: {outcome, key_id}}`, the shape `extract`'s `chain[].other_candidates[]` ships. **Always written, `[]` when no claim recognizes the block (and for a patch id), additive within each version; `outcome` is open** (`sound`, `unverifiable`, `invalid`). One claim on every honest path, several when the container holds more than one for the block. No claim-format change. Cost: unchanged without claims (37 to 39 ms for a 2,000-block listing), 91 to 93 ms with a sound claim for each of its blocks.
- **`sync accept --format json` prints `sync-accept-v1`** (RFC 174 §4.2; a new document): the counts the text prints, **`written_object_count`** (objects this run wrote that the repository did not hold before) and **`merged_object_count`** (objects it already held, to which the artifact added a signature; no new object was written for them), `recorded_author_key_count`, `dropped_signatures[]`, `claim_signatures[]`, `author_signatures[]` (the text does not print these) and `tag_signatures[]`, each `{outcome, key_id}` as `sync-pending-v1`'s signature object, and `claims_file` (`--claims-out`'s path, `null` without it; the claim ids file is still written). A refusal is `refusal-v1` and carries no count; a held lock is `lock-conflict` (it was the fallback `refused` for `sync accept` and for `bundle import`). The text form is unchanged.
- **`doctor --format json` prints `doctor-report-v1`** (RFC 174 §4.3, Amendment 2; a new document, plain `doctor` only): `verify` (a whole `verify-report-v1`, `null` when verification did not run), `issues[]` (`code`, `severity` closed `info|warning|error`, `message`, `recommendation`, **`repair`**), `summary` (`errors`, `warnings`, `info`, `total`, adding up) and `healthy`. **`code` is open with no exception**, and the page lists every `PRIKK-*` code `doctor` can print. **`repair` is typed where each recommendation is written, never read from its words**, the object of `verify`'s `ways_out[].repair`: `doctor --repair-index`, `--repair-wal-tail`, `--repair-pointer-index-tail` and `--repair-tails` are `command` repairs (`plan_first` true only for `--repair-tails`), a recommendation that needs a person's decision or a value is `manual`, and advice that types no action is `null`. A test holds the agreement both ways (every `argv` is in its prose; every command the prose names is the repair's or has a stated reason). `--format json` with a repair or recovery mode is a usage error (exit `2`). The text form is unchanged.
- **`unlock --format json` prints `unlock-listing-v1`** (RFC 174 §4.4; a new document, the listing only): `locks[]` with `path` (**relative to the repository's root, starting with `.prikk/`**; `unlock --lock` is unchanged, so join it with the repository's path), `kind` (**closed**: `active`, `ref`, `container:ref-pointer-index`, `container:ref-log`, `container:received-index`, `container:trust-policy`, `container:object-store`, `other`), `pid` and `start` (N), **`liveness`** (closed: `appears-running`, `does-not-appear-running`, `unknown`) and **`liveness_reason`** (closed, twelve values, the text's). `--lock`, `--yes` and `--force` with `--format json` are a usage error (exit `2`). The text form is unchanged.
- **`merge-plan --format json`: `merge-plan-v1`** (RFC 174 §4.5; new in 0.60.0, exit `0` for any plan status, a refusal is `refusal-v1`): `schema_version`, `baseline_block_id`, `left` and `right` (`{selector, target_block_id, operation_count}`), `status`, `outcome`, `reason` (`null` when there is no item), `action`, `action_message` and `items[]` (`side`, `operation` and `peer_operation` as `{index, op_seq, kind, path, asserted_by, folded_through}` or `null`, `outcome`, `reason_code`, `proof_phase`, `evidence_scope`, `witness_kind`, `witness_path`, `witness_node_id`); every field is always written. **`status`, `outcome` and `action` are closed kebab ids** (`blocked-conflict`, `conflict`, `inspect-conflict`), mapped from the text's `BlockedConflict`, `Conflict` and its sentence by one table the text is read from too (the page prints it); **`action_message` is prikk's own sentence, not promised in its wording.** `merge-evidence` has no JSON form (`--format json` on it is exit `2`). The text of `merge-plan` is unchanged.
- **`bundle verify --format json`: `bundle-verify-v1`** (RFC 174 §4.6; new in 0.60.0, exit `0`): `schema_version`, `ref_name`, `ref_state_id`, `tip_block_id`, `object_count`, `author_key_count`, `manifest` (`{repository_format, tool_version}`, `bundle-preview-v1`'s shape, or `null` for a bundle that predates the manifest section) and `note` (prikk's own sentence: **structure and internal consistency only, no signature is verified**, a verified bundle is not a trusted one; the text's `note:` line is the same sentence); every field is always written. **A bundle that does not decode is a `refusal-v1` with the id `input-undecodable`** (and `command` `bundle-verify`), as `bundle import` and `bundle preview` give it; the text of `bundle verify` is unchanged (its stderr, and exit `1`). `--format` takes `json` only and once.
- **`ref complete <ref> --plan-only` exits `0` without a maintainer seed** (RFC 172 §2): it used to refuse (exit `1`) for a missing seed. It prints the configured key id from its `.key-id` file (or `PRIKK_MAINTAINER_KEY_ID`) and a line saying what the real run needs (`the real run needs: the maintainer seed at <path> …`), and never opens the seed. The real run still proves the seed and refuses as before.
- **Authoring and delivery sentences** (RFC 172 §2): `setup` says `reusing the maintainer key <id> from <dir>` when it reuses one (it still does not refuse); the refusal of a command that signs a publication, on a machine that holds a usable author key and no maintainer seed in the key directory, ends with the first step (`prikk key generate --role maintainer --out <path>`, the trust line it prints, then `PRIKK_MAINTAINER_SEED_FILE`); the "not trusted by policy" refusal ends with `(adopted here: <ids>)`, and `key status` prints `adopted here: <ids>` after `binding: not-adopted`; **`key generate --out <path> --role author|maintainer`** prints the next steps of that role (with no `--role` the output is byte for byte what it was; `--role` without `--out` is a usage error; `--out` is not yet supported on Windows, so neither is `--role` there).
- **The author key each patch names** (RFC 172 §2): `show` prints `author <key id> (<outcome>)` under each patch; **`sync pending`'s text is unchanged** (the count line, then one patch id per line, nothing after it: the shape promised to planeter, pinned by a test), so the author is in its JSON, not on those lines; and `show --format json`, `status --format json` (each queued patch) and `sync pending --format json` gain **`author`**, always written: `{outcome, key_id}` or `null` for a patch with no AUTHOR signature (additive within `show-report-v1`, `status-report-v1` and `sync-pending-v1`). `outcome` is `sound`, `unverifiable` or `invalid` (open). **It is the key id the signature names, not a verified author:** `sound` means the signature verifies against the key material recorded for the id, and for a patch that arrived in a delivery that material came with it.
- **The closed sets of the JSON page are one list.** A marked block on `docs/src/reference/json.md` names every closed row and a test compares it with the rows. **Rows that changed (the page is unreleased):** `encoding` in `diff-report-v1`, `path-content-v1` and `tree-listing-v1`, `extract-report-v1`'s `chain_signature`, and the `outcome` of `chain[].signature` and `chain[].other_candidates[].signature` are now **open** (no consumer decides on them); `show-report-v1`'s `content.preimage.kind` is now **closed** (a content union's kind); `verify-report-v1`'s `ways_out[].repair.action` is closed.
- **Each release asset's `.build-info.txt`** says `ref: tag <version>` where it said `tag: <version>` (a rehearsal run of the release build says `ref: branch <name>`); the Linux ones also carry `runner-image:`, the versions of `cc` and `ld`, and `second-build: equal …` (see the *Changed* entry on the Release page).
- **`prikk help tag`** gains one `note:` line stating which tip `tag create --target <ref>` names: the ref's tip as the command reads it, before it writes (the `target block:` line it prints), not a publication that completes while it waits for a lock; `branch create --from <ref>` waits for a running `seal` as a whole and names the published tip. **No output of `tag create` changes, and no behaviour:** the rule is what the command has always done, stated (and held by a test) after external review 058 §2.5 measured it (24 of 31 tag creates that waited through a `seal` ended at the old tip, every one waiting for the object-store or pointer-index lock).
- **`prikk help` lines, by command** (every changed line against 0.59.0's binary): `sync` (`sync accept` gains `[--format json]` and a `note:` naming `sync-accept-v1`; `sync pending`'s note names the author key; `ref complete` says `--plan-only` writes nothing and needs no seed), `doctor` (`[--format json]`), `unlock` (`[--format json]`), `merge-plan` (`[--format json]`), `bundle verify` (`[--format json]`), `log` (`[--after BLOCK] [--paths]`, and what they read), `key generate` (`[--role author|maintainer]`) and `tag` (the note above). The top-level `prikk help` is unchanged.

### Fixed — `curve25519-dalek` 5.1.0, for `RUSTSEC-2026-0620`

`Cargo.lock` moves `curve25519-dalek` from 5.0.0 to 5.1.0 (a two-line change; `ed25519-dalek` 3.0.0 is unchanged and its requirement is still satisfied), the upstream's fix for the AVX-512 backend returning invalid points for certain valid inputs (the Security entry above). **What else 5.1.0 changes, read from its CHANGELOG and the crate's source:** new API nobody here calls (`CompressedEdwardsY::decompress_rfc8032` and `decompress_nist_full`, `EdwardsPoint::vartime_triple_scalar_mul_basepoint`, `HalfWidthScalar`); a performance change to the field squaring of the 64-bit `serial` backend (squaring `FieldElement51` directly), which is **the backend the release assets use**; a refactor of the double-base multiplication that Ed25519 verification runs (`vartime_double_base`: the NAF digit step becomes a shared macro); Lean verification files; no new runtime dependency (one new dev-dependency). Nothing prikk prints, writes or signs changes: an Ed25519 signature is deterministic, and the tests and the smoke (which verifies signatures made by the 0.44.0 asset) pass on it.

### Fixed — on Windows a wait for a lock could refuse at the moment its holder released it

A defect in 0.59.0 (found in a CI run of the Windows suite, 1 of 6 Windows CI runs that day). A lock file whose holder is releasing it keeps its name for a moment on Windows and cannot be opened (`ERROR_ACCESS_DENIED`, the same state `retry_denied_create` already handles for a create), so a waiter's read of it failed and the waiter refused with `(waited 0.2 s: the holder could not be read)` and a sentence naming `prikk unlock`, for a lock that was gone a moment later. A read that fails while waiting is now looked at again for the 250 ms a body being written gets: a file then gone retries the create, one then readable is judged as any other, and one still unreadable after the 250 ms is refused as before, with the same words. `prikk unlock`'s listing and the in-flight judge (`verify`, `doctor`, the writers' precondition) read a lock file the same way and now settle a failing read for the same 250 ms instead of reporting an error. On Linux and macOS a released lock reads as gone at once, so a release never met this; there, the only change is that a lock file that cannot be read is reported 250 ms later. Not yet measured on Windows outside CI.

### Fixed — a loser of two concurrent `prikk init`s printed an i/o error, and `init`'s lost-marker refusal gave one way out where there are two

Two `prikk init`s started in the same directory at the same moment: the one that lost the race printed `i/o error: File exists (os error 17)`, or `i/o error: directory entry disappeared: FORMAT.tmp.…` when the other `init` renamed its marker's temporary while the loser listed the directory. It now says another `prikk init` was creating the repository and to run `prikk init` again, which finishes it (id `concurrent-init`); the exit code is `1`, as before. And where `init` found no marker over a state that is not a killed `init`'s it said only that the marker is lost and to run `format upgrade` or restore a copy, which is wrong for a loser that met a repository another `init` is still creating: it now gives both branches. The sentences are in Output changes. An entry that vanishes while `init` lists the directory has, in the store, the `i/o` kind `NotFound` (see Upgrading).

### Changed — the Release page claims a rebuild only for what the release job rebuilt, and says the hash depends on the system's C toolchain

0.59.0's Release page said that for `x86_64-unknown-linux-gnu` a rebuild's SHA-256 is equal to the asset's. That was measured between local rebuilds on one system, never against the published asset, and it is false across C toolchains: the 0.59.0 asset (built on GitHub's `ubuntu-26.04` image 20261122.9.1, linked by GCC 15.2.0) differs from a rebuild with GCC 16.2.1, the same program with different C startup code and linkage (`.comment`, `.plt`/`.rela.plt`, and `.text` 48 bytes apart; neither embeds a host path). The page of 0.59.0 was corrected by hand on 2026-11-28; from this release the generator does not claim it at all. The Linux build jobs now record, in each `.build-info.txt`, the runner image (`runner-image:`), `cc --version` and `ld --version`, and **rebuild the binary at a second checkout path on the same image** (`scripts/second_build_check.py`): the job fails, and nothing is published, unless the two SHA-256 values are equal; it appends `second-build: equal …` only then. The page's appendix says, for a target whose build-info records that line, that the release job rebuilt it on that image and the two values were equal, **and that for any other C toolchain nothing is claimed**; for a target without the line it claims nothing about a rebuild. This replaces RH1's check, which compared local rebuilds only with each other. `scripts/reproducible_rustflags.py` and the commands on the page are unchanged. **The build moved to its own reusable workflow, `release-build.yml`, which `release.yml` calls and which can be dispatched by hand on any ref to rehearse the whole build (all four targets, the second build included) without publishing anything**, so the first run of the new steps need not be a tag, which is never moved; the release procedure gains that rehearsal. Each `.build-info.txt` now says `ref: tag <version>` (or, in a rehearsal, `ref: branch <name>`) where it said `tag: <version>`. Exercised before the cut: the second-build script ran against a detached worktree of the commit on `x86_64` (equal; and a first binary altered by one byte fails the step), and the rehearsal itself is run on GitHub, on the commit to be tagged.

### Changed — `prikk show <block>` derives its starting state from the nearest verified checkpoint

`show <block-id>` (and `show` of a queued patch through its recognition claim's anchor) used to replay the lineage from the first block to find the state a block's own patches fold onto, so its cost grew with the height of the history. It now starts from the nearest checkpoint this repository has replay-verified and an adopted maintainer key signed, at most 63 blocks back — the same function and the same four conditions `seal` uses, no weaker for a reader — and replays the whole lineage as before wherever there is none. On a 2,000-block history of one-line edits (release build, 0.59.0 against this change) a `show` of the block at height 1,001 makes 4,176 `pread` calls where it made 8,172, and at height 2,000 8,072 where it made 16,064. It also opens each container file of the object store once instead of once per object read (68 `openat` calls at height 2,000, where it made 48,204), so the wall time at height 2,000 goes from about 33 ms to about 10 ms, and a `show` of every block of the 2,000, one after another, from 35 s to 13.5 s (re-measured on the release build of this version against 0.59.0's, alternated, on tmpfs). This change alters nothing `show` prints, in prose or in JSON (a test shows every block of a 150-block history with a merge block and a rollback block both ways); what `show` gained in this release is the `author` line and field and `recognized_by` (below), and their reads are in the counts above. The reads of every block and patch below the checkpoint remain, as they do in `seal`; `show` still grows with the block's height, so a tool that calls it once per block pays the square of the history's length (the guide's *Cost* paragraph says how to plan by it). A repository whose record is empty — a received ref nothing has verified yet — costs what it cost in reads, and a little less in opens.

### Changed — breaking once: `log --ref` and `worktree-status --ref` with a value that names nothing a point can be exit `2`

`log --ref <value>` and `worktree-status --ref <value>` with a value that is neither a ref name nor a block id (`nothex`) were exit `1` with their own `invalid name: …` sentences and nothing on stdout; they are now a usage error, exit `2` with nothing on stdout, with the sentence `diff`, `tree`, `cat`, `extract` and `checkout` already gave, from one function that every reader calls. The same function decides the other half of the rule: a well-formed point that names nothing the reader can read at is `point-not-found` (exit `1`) in every reader, including a block id of another kind (it was `refused`), and for `log` and `worktree-status` a block id where a branch is needed. Migration: a script that tests for non-zero is unaffected; one that matched exit `1` for a malformed value matches `2` (see Upgrading and Output changes).

### Changed — one place prints `refusal-v1`, for every command with a JSON form

Twelve commands with a JSON form printed nothing on stdout at a refusal (`status`, `worktree-status`, `log`, `show`, `diff`, `tree`, `checkout --patch-plan`, `branch`, `tag`, `sync pending`, `verify` and `trust maintainer list`; a malformed key in `trust maintainer add`, a missing file for `archive verify` and one for `bundle preview` too), while `cat` and `extract` printed one. Every refusal of a command with a JSON form is now a `refusal-v1` on stdout (exit `1`, the prose still on stderr), printed by one function, and only when nothing else was written to stdout, so a report that exits `1` is never followed by a second document; `refusal-v1` gains `details`, typed values from the raise site. The ids, the `details` objects and the ids whose refusal leaves the repository as it was are on the [JSON output](docs/src/reference/json.md) page, each held by a test; nothing about a command's text or exit code changes. `bundle import` meeting a held lock now says `lock-conflict` where it said `refused`.

### Changed — `verify` no longer fails on received history signed by a key you have not adopted, when only `remotes/` reaches it

A bundle or archive import, or a sync accept, brings history signed by a key this repository has not adopted. That history is not verified here, and `verify` used to fail (`publication-trust`, exit `1`) for every object of it even though no branch or tag of yours reaches it. It is now information, `received history signed by <key>, which this repository has not adopted, is not verified`, with the command that adopts the key, and `verify` exits `0` when that is the only finding; `doctor` gives it `info`, and `prikk format upgrade` no longer refuses a repository whose only trust finding is such history. **Anything a local branch or tag reaches stays a failure, exactly as before, as does an object with no MAINTAINER signature and one signed by an adopted key that does not verify** (a forged signature under an adopted id is a failure on received history too). Adopting the key with `prikk trust maintainer add` is still how you come to trust the history.

### Changed — `tag create --target <ref>` names the tip the command read, and says so

No behaviour changes: the tip a `tag create --target <ref>` names is the ref's tip as the command reads it, before it writes, and a publication that completes while the tag waits for a lock to be written is not reflected. The `prikk help tag` note, the [command reference](docs/src/reference/commands.md) and a test now state it, after an external review measured it (24 of 31 tag creates that waited through a `seal` ended at the old tip, every one of them waiting for the object-store or the pointer-index lock). `branch create --from <ref>` waits for a running `seal` as a whole and names the published tip.

### Added — a JSON reference page, and `--format json` for `sync accept`, `doctor`, `unlock`, `merge-plan` and `bundle verify`

[JSON output](docs/src/reference/json.md) is the contract for every `--format json` document: 28 schemas, each field with its type, presence, values (closed or open) and the release that added it, the exit-code promise, the `refusal-v1` ids and `details`, and the closed sets. A test (`j1d_conformance`) runs every form on real repositories and fails when the page and the binary disagree. Five forms are new: **`sync accept`** (`sync-accept-v1`, the counts and every signature), **`doctor`** (`doctor-report-v1`: the whole `verify` report, and each issue with a typed `repair` decided where its recommendation is written), **`unlock`** (`unlock-listing-v1`: the listing, with repository-relative paths, and the holder's liveness), **`merge-plan`** (`merge-plan-v1`: `status`, `outcome` and `action` are closed kebab ids read from the one table the text is read from, and `action_message` is prikk's own sentence) and **`bundle verify`** (`bundle-verify-v1`: structure and internal consistency only, no signature is verified). `merge-evidence` has no JSON form. The fields are in Output changes.

### Added — `log --paths`, `log --after`, `truncated`, and who first sealed a block

`log --paths` adds each listed block's operations (kind and paths, no content) from one replay of the history, so a per-block index costs one `log`, not one `show` per block; `log --after <block-id>` lists only the blocks after one, so an increment costs the increment; `log --format json` says when it listed fewer blocks than the ref holds (`truncated`); and `log` and `show <block>` say which held recognition claim first recognized a block, and who signed it (`recognized_by`). The costs, measured on a release build of a 2,000-block history, are in Output changes; `show`'s own cost is in its entry above. `log --paths` and `--after` read local refs, and refuse a received one.

### Added — the author key each patch names, and the first step for an author-only machine

`show` and `sync pending --format json` and `status --format json` print the AUTHOR key a patch's signature names, with `sound`, `unverifiable` or `invalid` (it is the id the signature names, not a verified author; an author key is continuity, never a trust decision). `setup` says when it reuses a maintainer key, and a machine that holds an author key and no maintainer key is told, at the first command that needs one, to run `key generate --role maintainer --out <path>`, the trust line it prints and then to set `PRIKK_MAINTAINER_SEED_FILE`; the "not trusted by policy" refusal and `key status` list the keys this repository has adopted; `key generate --out <path> --role author|maintainer` prints that role's next steps; and `ref complete <ref> --plan-only` needs no seed, so it can be run in a repository someone else wrote. [The proposal guide](docs/src/guide/propose-work.md) says how an author's work reaches a maintainer; the sentences are in Output changes.

## 0.59.0 — 2026-11-28

### Security

- **`sync seal` kept, for every checkpoint of a batch, the whole state that checkpoint's snapshot is written from, so a batch in a tree that gains a path per claim took memory that grows with the square of the batch; and every claim copied the object index while it held it.** The peak `VmData` of one `prikk sync seal heads/main --claims <file>`, measured on 0.58.0 (Linux, planeter's growing shape: each claim adds one new 80-byte file, claims accepted in a maintainer's repository first): **6 MiB at 1,000 claims, 26 at 3,000, 57 at 5,000, 111 at 7,500 and 181 at 10,000**, of which about 0.81 × claims² bytes were the retained states. A tree that does not grow (planeter's second shape: 10,000 one-line edits to 50 files) has no square, but held the index twice: 64 MiB at 10,000 claims. **Reach:** a forge, or any process, that seals a batch a peer sent it onto a tree that gains paths; the batch's size is the peer's, bounded by the artifact's byte limit. **Affected: 0.58.0 (measured).** Earlier versions derive each claim from disk and keep no states; **none was measured, so none is offered as a way round.** **No advisory. Action: upgrade.** **0.59.0 holds one state at a time:** the plan reads the batch once and, onto the current branch only, applies it once without computing entries or roots (that pass's only product is the state the in-the-way check judges); the loop advances a second, running fold one claim at a time and writes a checkpoint's snapshot from that claim's state alone; and a claim drops its read snapshot of the object index before it opens its write session, so a write extends the one kept index instead of copying it. **0.59.0, measured on the release candidate against the published 0.58.0 binary, the same artifacts, alternated: 3 MiB at 1,000 claims, 9 at 3,000, 15 at 5,000, 25 at 7,500 and 31 at 10,000, about 3 KiB per claim: linear** (0.58.0 in the same runs: 6, 27, 56, 111 and 183). **The memory fix of this entry alone took the growing shape at 10,000 claims from 181 to 41 MiB** (measured at that step); the changes under `### Changed` below, which also stop `sync seal` reading the whole ref log and every stored claim, took it to 31. **Past 10,000 nothing was run:** the slope puts 100,000 growing claims at about 0.3 GB against about 8 GB for the square (an extrapolation, not a measurement). **The fixed-size shape at 10,000 claims: 63 → 23 MiB** (0.58.0: 63, 57 and 63; 0.59.0: 23, 23 and 23). **Time falls** (CPU seconds, three runs each of the fixed shape and one to two of the growing, alternated, on a machine shared with other work: **10,000 fixed 70, 60 and 50 s → 8, 6 and 6, about 60 → 6**; 10,000 growing 91 → 46; 7,500 growing 52 → 25; 5,000 growing 31 and 26 → 15 and 11); the memory fix alone moved the fixed shape 60 → 59, and the rest is the two entries below that remove the ref-log walk and the quadratic parent check. **No output moves:** the block, blob, ref-state, ref-log and pointer-index containers a batch leaves hash identically on 0.58.0 and on the candidate at 1,000, 3,000, 5,000, 7,500 and 10,000 growing claims and at 10,000 fixed (one hash for each size across every run, old and new), and a build that leaves one entry out of each checkpoint's snapshot hashes differently (measured at the memory fix), so the comparison can fail. **What remains** is the linear cost (about 3 KiB per claim: the stored claims and their index, the object index, the running state; not attributed site by site on the final build) and the time: the state root of a tree that gains a path per claim re-pairs every later leaf, so building it for each claim is quadratic in time, and that is a property of the format the root has today, not of this change.

### Upgrading

- **A command that writes now waits for a lock, or a ref publication in flight, whose holder appears to be running: up to 5 seconds for each one it meets,** where it refused at once (Output changes has the texts). A script that chains commands against a long-running holder waits before the same refusal; `PRIKK_LOCK_WAIT_SECONDS=0` restores the old timing. **A value that is not a whole number of seconds from 0 to 300 never makes prikk wait:** `off`, `false`, `-1`, `0.5`, an empty value or `301` refuses at once, with today's sentence and ` (not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "0.5")` (only `0` turns the wait off by design). `verify`, `status`, `doctor`, `unlock` and `compact` never wait.
- **If you call the `prikk-store` library:** new, additive: `directory_accepts_new_entries(&Path) -> io::Result<()>`, whether this user may create an entry in a directory (`access(W_OK | X_OK)` by the real user id on unix; `Ok(())` elsewhere); `prikk setup` and `prikk key generate` ask it of a seed's directory before they write anything.
- **If you call the `prikk-store` library:** a lock acquisition (`ActiveLock::acquire`, `RefLock::acquire`, `acquire_container_locks`) and the write-path publication precondition (`ensure_may_publish`, `ensure_no_incomplete_publication`) now wait, as the `prikk` commands do, for a holder that appears to be running, up to `PRIKK_LOCK_WAIT_SECONDS` (default 5, `0` off). New, additive: `refuse_without_waiting()` (a process that reports or repairs calls it once, and every stop is then refused at once), and the constants `LOCK_WAIT_ENV`, `DEFAULT_LOCK_WAIT_SECONDS` and `MAX_LOCK_WAIT_SECONDS`. With the `test-support` feature: `lock_body_naming_running_process_for_test`.
- **If you call the `prikk-store` library:** `SealBatchPlan::open` takes the batch's claim ids as a third argument (`&[ObjectId]`: the order `sync seal --claims` seals them in), which is what lets it read only the stored claims the batch needs; and `plan_seal_batch` and `SealBatchPlan::fold` gain a last argument, `current_branch: bool`: pass `true` when the batch seals onto the current branch (the in-the-way check will run and needs the state the batch ends in), `false` otherwise. A plan folded with `false` has no such state, and `require_nothing_in_the_way_for_seal_batch` over it skips itself.
- **If you match on `prikk_store::WayOut`** (already `#[non_exhaustive]`): new variant `RefLeadWithSealedQueue(String)`, the way out of a pointer lead whose queue is sealed into it; `RefPublicationIssue` is unchanged in its public fields.
- **If you call the `prikk-replay` library:** new, additive: `PathChange`, `NodeLifecycleState::live_paths`, `NodeLifecycleState::record_path_changes` and `NodeLifecycleState::take_path_changes`. A state journals the paths its mutators add and vacate only after `record_path_changes`; `==` ignores the journal.
- **If you call the `prikk-store` library:** more new, additive names: `plan_remove_ref_candidates`, `remove_ref_candidates` and their report types (`RemoveRefCandidatesReport`, `RefCandidateOutcome`, `RefCandidateAction`, `RefCandidateKind`), `RefTmpNonFile` (a field of `RepositoryVerification`), `missing_ref_state_sentence`, `refine_incomplete_publication`, `upgrade_repository_format_in`, `RepositoryLayout::open_allowing_lost_marker` and `RepositoryLayout::holds_nothing_yet`; and new variants on enums that are already `#[non_exhaustive]`: `FormatUpgradeOutcome::MarkerRestored`, `CompletionRefusal::PublicationChanging`, `RecoveryEntryKind::Remove`. **`RefPublicationIssue` gains three crate-private fields and is now `#[non_exhaustive]`,** so a struct literal of it, or a pattern that names its four public fields without `..`, no longer compiles (`verify` builds them; its public fields are unchanged, and a later field will not break you again).

### Output changes

- **`prikk unlock` (the listing's liveness and reason, and `--lock` without `--force`) and the refusal of a command that waited, for a holder that exited at the moment it was judged** (Linux: a pid reaped between the two reads of `/proc`): before, the reason read `a field of the holder record is missing or could not be read here` and the liveness was `unknown` (`unlock --lock` refused without `--force`; a waiting command's refusal ended `(waited N s: pid N: a field of the holder record is missing …)`); after, the reason reads `no process has the recorded pid` and the liveness is `does not appear to be running`. A live pid whose field is really unreadable still reads as before.
- **`prikk setup … --author-seed-out/--maintainer-seed-out <path>` and `prikk key generate --out <path>` when the seed's directory is missing or is a file:** before, `setup` printed `initialized Prikk repository at …`, then `error: failed to create <path>.key-id: No such file or directory` (exit 1, a `.prikk` left behind), and `key generate` named `<path>.key-id`; after, exit 1 with `error: cannot write the seed to <path>: the directory <dir> does not exist; create it first (\`mkdir -p <dir>\`), because prikk does not choose where a secret lives` (or `<dir> is not a directory`), before anything is written. For a directory that exists but cannot be written the sentence is `error: cannot write the seed to <path>: the directory <dir> is not writable: Permission denied (os error 13); fix its permissions (`chmod u+wx <dir>`) or name another directory`; before, `setup` printed `initialized …` first and failed on `<path>.key-id`. Nothing else changes: with the directory present both commands print what they did.
- **Every writer that finds a lock held by a process that appears to be running, or a ref publication in flight** (`commit`, `seal`, `sync seal`, `sync build`, `sync accept`, `tag create`, `branch create`, `merge`, `bundle import`, `archive import`, `trust`, and the rest; not `verify`, `status`, `doctor`, `unlock`, `compact`): before, refused at once, with `lock conflict: <kind> lock already exists: <path> -- run \`prikk unlock\` …` or `precondition not met: another command is publishing <ref> (pid N, from its lock); run this command again when it finishes`. After, it **waits, up to 5 seconds for each lock or publication it meets** (a command that meets several holders in turn waits for each, so its whole wait can be longer than 5 seconds; `PRIKK_LOCK_WAIT_SECONDS`, a whole number of seconds from 0 to 300, `0` is the old behaviour), and goes on if the holder finishes. **Two new texts, both on stderr:** after one second of waiting, one line, `waiting for the active lock held by pid N (it appears to be running); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)` (a publication: `waiting for another command to finish publishing <ref> (pid N, from its lock); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)`); and, when the wait ends in a refusal, today's sentence with ` (waited 5 s: pid N still appears to be running)` (a publication: ` (waited 5 s: the other command is still publishing)`; a holder that stopped running while it waited: ` (waited 0.5 s: pid N: no process has the recorded pid)`; a holder whose record became unreadable, or whose body stayed incomplete, while it waited: ` (waited 0.3 s: the holder could not be read)` or ` (waited 0.3 s: the lock body stays incomplete)`) added at its end. **Exit codes, finding ids and stdout do not change.** A holder that does not appear to be running or cannot be judged is refused at once with today's sentence and nothing added; **a lock whose body is still incomplete is looked at again for 250 ms** (a lock file is created empty and written a moment later) and is refused after that with today's sentence. **A script that chains commands against a long-running holder now waits up to 5 seconds before the same refusal**; `PRIKK_LOCK_WAIT_SECONDS=0` restores the old timing. **A mis-set variable** (`off`, `0.5`, `-1`, an empty value, `301`) never makes a command wait: where a wait would begin, the refusal is at once, today's sentence (the `lock conflict:` prefix, or `precondition not met: another command is publishing …`) followed by ` (not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "0.5")`; a command that meets no holder prints nothing about it.
- **`prikk doctor --rebuild-pointer-index` (plan and run) over a completable lead whose queue is already sealed into it** (a `seal` stopped between its pointer and its ref-log record; the G3 state above): before, `N ref(s) have a completable lead; run \`prikk ref complete <ref>\` first -- a rebuild would drop an authorized transition: <refs>`; after, `N ref(s) have a completable lead; for <ref>, whose queued patches are already sealed in it: run \`prikk seal --allow-no-audit\`: it finishes the publication and the queue, and needs a maintainer key adopted here; \`prikk ref complete <ref>\` would finish the publication alone, needs the same key, and leaves the \`seal\` still due[; for <other refs>: run \`prikk ref complete <ref>\` first] -- a rebuild would drop an authorized transition: <refs>`. Every other lead keeps the first sentence, unchanged; exit code (`1`), prefix and nothing written are unchanged.
- **`prikk verify` and `prikk doctor` (the `ref-publication [PRIKK-VERIFY-REF-POINTER-LEADS-LOG]` finding, the `way out [a ref's pointer and log disagree]` line, doctor's `recommendation:`), and the refusal of every writer (`commit`, `seal --ref`, `sync seal`, `branch create`, `tag create`, `merge --into`, `sync adopt-tag`, `uncommit`, `rollback-draft`, `trust maintainer add`/`remove`, a `doctor` repair), for a `seal` that stopped between its pointer and its ref-log record** (the pointer is one transition ahead of the log **and** the active queue is exactly the patches of the Block the pointer names): before, `…; run \`prikk ref complete heads/main\`` in all of them, while `status --format json` named `prikk seal --allow-no-audit` as the route of the same queue: two first steps for one state, and `ref complete` first left `verify` at exit `1` (`PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`) until the `seal` ran. After, they say one thing: `…; run \`prikk seal --allow-no-audit\`: it finishes the publication and the queue, and needs a maintainer key adopted here; \`prikk ref complete heads/main\` would finish the publication alone, needs the same key, and leaves the \`seal\` still due` (the writers' refusal also says `and the queued patches are already sealed in block <id>`; `merge --into` says `has an interrupted publication and its queued patches are already sealed in it; run …`). **Both steps need a maintainer key adopted here:** `ref complete` refuses without the maintainer seed (`--plan-only` too), as `seal` does (measured), so no sentence offers a keyless way. Either order ends at the same tip with `verify` at `0`. **A lead with no queue sealed into it** (a killed `branch create`, `tag create`, `merge`, `sync adopt-tag`, or a `seal` whose queue is not that Block's) **keeps naming `run \`prikk ref complete <ref>\``, unchanged.** Exit codes, the finding id and the JSON are unchanged (`verify --format json` carries no way-out text), and `status --format json`'s `queue.already_sealed.route` is unchanged (`prikk seal --allow-no-audit`).
- **`prikk verify` / `prikk doctor` while another command publishes** (a `sync seal`, a `seal`, a `tag create`): before, exit `1` with `stage local-tag-trust: failed: integrity error: ref heads/main names missing RefState <id>` and `repository verification did not complete every stage` (`doctor`: `PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE`) for a repository with nothing wrong; after, the run judges the moment it started at, and its verdict is the repository's (exit `0`, or the existing `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding of 0.58.0). A RefState that is truly missing is reported exactly as before. No stage status, condition id or doctor code is new.
- **`prikk sync seal` (and `seal`, `commit`, `merge`, `branch`, `tag create`, `sync adopt-tag`, `uncommit`) when another command publishes a ref that has no history yet while this one checks:** before, exit `1` with `repository mutation is blocked by incomplete ref publication; run verify/doctor and use signer-backed seal retry`, for a repository with no incomplete publication (a `sync seal` of 301 claims beside a `tag create` loop on tmpfs: 366, 72 and 372 refused rounds of 400, 94 and 400); after, the command proceeds.
- **The same refusal's rewrite** (the sentence that names `prikk ref complete <ref>`): before, a lead whose publisher was still running was named an interrupted publication; after, it is `another command is publishing <ref> (pid N, from its lock); run this command again when it finishes` (the 0.58.0 sentence), and a lead that has finished by the time the sentence is worded is `the pointer and the log of <ref> disagreed when this command checked and agree now; run this command again`, after the same `error: precondition not met:` prefix. A genuine interrupted publication still reads `… run `prikk ref complete <ref>``.
- **`prikk log --ref`, `tree`, `cat`, `diff`, `extract`, `checkout --plan-only`, `merge-evidence`, `merge-plan`, `worktree-status`, `show`, `sync have`, `sync summary`, `sync compare`, `sync build`, `sync tags`, `bundle export`, `bundle preview` while another command publishes the ref they read:** before, exit `1` with `integrity error: ref <ref> points to missing RefState <id>` (or `names missing RefState`, `history RefState <id> is missing`, `missing RefState object: <id>`, `missing Block <id>`), and `cat` and `extract` as `refusal-v1` `damaged-repository`, for a repository with nothing wrong (on tmpfs, 3 of 3 runs of a `sync seal` of 300 claims beside a reader loop); after, the command answers for the ref as it was when it read the pointer. A RefState or Block that is truly missing is reported with the same words, exit code and `refusal-v1` id as before.
- **`prikk tag create --target <ref>`, `branch create --from <ref>`, `branch close`, `seal` and `merge` in the same situation:** before, `--target ref <ref> RefState <id> is missing` (`--from ref <ref> RefState <id> is missing`, `branch <name> RefState <id> is missing`, `current ref <ref> points to missing RefState <id>`) and exit `1`; after, the command proceeds.
- **`prikk verify` / `prikk doctor` while a `commit` or a `seal` runs** (the queue is written in one order by a commit and emptied in another by a seal): before, exit `1` with any of `a queued commit you were told had succeeded (sequence N) is no longer present at all`, `… disagrees with the WAL in a way the WAL's own sound prefix cannot explain (RFC 166)`, `sequence N does not match the queued commit you were told had succeeded`, `active WAL metadata: missing for non-empty WAL` (`doctor`: `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MISSING`, `PRIKK-DOCTOR-COMMIT-WITNESS-*`), `lifecycle-cache [divergence] … is missing and cannot be treated as genesis`, `object … references missing block patch`, for a repository with nothing wrong (50 of 54 `verify` runs beside a 100-commit loop on tmpfs); after, the run reads the queue as one moment and every one of these is gone (0 of 298 runs). A queue that truly lacks an acknowledged commit is reported with the same words and exit code as before.
- **`prikk verify` / `prikk doctor`, `tag create`, `branch create/close`, `merge` and the other writers that meet a queue holding a settled publication while the `seal` that made it is still running:** before, `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING` (error, exit `1`) and `repository mutation is blocked by incomplete ref publication: a seal stopped after it published, before it cleaned the queue … run prikk seal --allow-no-audit`; after, the existing `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding (`info`) and `another command is publishing <ref> (pid N, from its lock); run this command again when it finishes`. A seal that did stop is reported as before: the answer changes only when the active lock's holder appears to be running.
- **`prikk verify`, `ref complete`, and every writer, for a ref whose lead changes between two reads** (a `sync seal` publishes one claim per publication, back to back): before, `PRIKK-VERIFY-REF-DIVERGENCE` / `repository has interrupted or divergent ref publication state` (1 of 18 `verify` runs on tmpfs) or `repository mutation is blocked by incomplete ref publication … signer-backed seal retry` (1–5 `tag create`s per tag race on tmpfs); after, `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` (`info`) and `another command is publishing <ref>; run this command again when it finishes`. **This has been there since 0.58.0's F2**, and the sentence a user saw was `repository mutation is blocked by incomplete ref publication; run verify/doctor and use signer-backed seal retry` for a healthy repository (a `tag create` racing a `sync seal`; running the command again worked). The cause of the second was in the judgement itself: it read the ref's pointer and then its log, and a publication that completed between the two reads left the pointer **behind** the log, a lead that was never there, which no lock explained. It now reads the log first (the same order as every other read here). **When the lead changes between the two reads and no lock names its publisher,** the two sentences that name a pid lose it: `prikk ref complete <ref>` prints `error: <ref> is being published by another command right now; run this command again when it finishes`, and `verify`/`doctor` print `ref-publication [PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT]: a publication of <ref> is in flight; nothing to complete, run verify again when it finishes` (both keep `(pid N, from its lock)` when a holder names it, as in 0.58.0; exit codes unchanged).
- **`prikk sync tags` and `sync adopt-tag` while a `tag create` publishes:** before, the new tag was listed as received for the time between its object being written and its pointer being written (a loop of `tag create` beside a loop of `sync tags`, 25 s, listings of tags that were local at the end: tmpfs 7, 22 and 5; disk 1,233, 1,229 and 1,603); after, it is not listed: `tag create` and `sync adopt-tag` take the ref's lock **before** they write the Tag object and publish under it, and a reader that finds a Tag no ref targets asks that lock (then the pointers again) before it calls the tag received. `sync tags` also no longer fails with `integrity error: missing Tag object: <id>` for a tag whose container record is written and whose index entry is not yet (256, 277 and 277 such refusals of about 3,000 `sync tags` in 25 s beside a `tag create` loop on disk, on 0.58.0; 0 now).
- **`prikk rollback-draft` when the ref moved while it planned:** before, `integrity error: rollback inverse target <a> does not match current ref target <b>` (or `… preview target … inverse target …`); after, `error: precondition not met: <ref> moved while this command planned: its tip was <a> when it was read and <b> when it was read again; run this command again`. `rollback-preview` reads the pointer once for both its plans, so `inverse target … does not match replay target …` can no longer come from a publication.
- **`prikk verify` / `prikk doctor` (text) while a writer holds the active lock, for a `Block` or `RefState` that nothing reaches yet:** before, `warning: block <id> is reached by nothing in this repository -- its publication trust was not checked; the bytes stay, and no command removes them yet` (doctor: `PRIKK-DOCTOR-UNREACHED-OBJECT`, a warning) and `unreached objects: N`, in 31, 38 and 38 of 44 `verify` runs on tmpfs and 585 of 2,175, 265 of 970 and 260 of 893 on disk beside a commit-and-seal loop, for a Block that was milliseconds from published; after, the existing `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding (`info`) replaces the warning (0 warnings in the six loops; 0 of 2,345 `doctor` runs whose `issue summary:` counts did not add up to its finding lines). It applies only while **another running process** holds the active lock, or the lock changed while the run read, or the object has been published by the time the run asks again; a Block a refused round left behind is printed as before once the writer has finished. **The count line `unreached objects: N` can still show objects a running writer had not reached yet** (1 to 2 of 42–43 `verify` runs on tmpfs and 83 to 194 of 742–1,568 on disk in the same loops, exit `0`): it is a count, not a warning, and the text-side twin of `verify --format json`'s `unreached_objects`. Exit codes are unchanged (the warning never changed them), and `verify --format json`'s `unreached_objects` keeps listing what the read found.
- **`prikk verify` while the active queue changes on every one of 24 bounded reads and another command holds the active lock:** the `active-wal-metadata` and `commit-witness` stages stay `evaluated` and say, in the text form, `(not classified: the active queue changed on every read while another command (pid N) held the active lock)`, and the existing `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding is printed. (Not reached in 254 reads beside a commit-and-seal loop; the guard exists so the exhausted case cannot read as damage.)
- **A `commit` on a branch with no published history, while another command publishes it for the first time:** before, `integrity error: ref <ref> pointer is missing but ref-log history exists; preserve the repository and restore from backup (this is not a genesis repository)`; after, the commit sees a published ref.
- **`prikk branch switch heads/<b>` when `heads/<b>`'s own queue holds a path the switch would change on disk:** before, exit `0` (in 0.56.0, 0.57.0 and 0.58.0; 0.55.0 refused a queued edit, deletion or rename and kept a queued new file) with the sealed bytes written over, or the file deleted from, the work you had committed and not yet sealed: a queued new file was deleted (`files deleted: 1`), a queued edit was reverted, a queued deletion was written back, a queued rename was undone. After, exit `1` before any write (nothing on disk, the pointer or the record moves), `error: precondition not met: refusing to switch to heads/<b>: its queue holds N commit(s) that change <paths>, which the switch would overwrite or delete on disk (nothing was written); `prikk seal --allow-no-audit --ref heads/<b>` publishes them and keeps your files, or `prikk uncommit <id>` takes the newest commit back and leaves your files`. Five paths are named, then `and N more`; a queue whose paths cannot be named says `with changes to paths it cannot name`; while a switch or checkout is marked interrupted `uncommit` refuses too, so the sentence then names `seal` alone. A queue that holds no path the switch changes (a file created and deleted again) switches as before, and a queue owned by another branch is refused as before. The two commands work from that state: `seal --ref` then the switch exits `0` with every file kept (`files written: 0`); `uncommit <id>` leaves every file (a switch after it then asks, as always, for a worktree clean against the branch you are on). JSON is unchanged (the refusal is prose on stderr, exit `1`).
- **`prikk merge --into <the current branch>`, `prikk archive import --adopt` and `prikk bundle import --adopt` landing the current branch, and `prikk branch create <the current branch> --from …`, when an active queue owned by *another* branch holds a path the command would change on disk** (the record that `commit --ref <other>` writes names that branch with its queue folded on top): before, exit `0` (every release since 0.56.0) with the sealed bytes written over, or the file deleted from, the work you had committed and not yet sealed: a queued new file was deleted, a queued edit reverted, a queued deletion written back (measured, ten of twelve combinations of four commands and three shapes; an adoption that leaves a queued deletion's file absent changed nothing and is unchanged). After, exit `1` before the first write, with the whole repository byte-identical (no marker, no object, no journal): `error: precondition not met: refusing: heads/feature's queue holds 1 commit(s) that change queued.txt, which merging heads/topic into heads/main would overwrite or delete on disk (nothing was written); `prikk seal --allow-no-audit --ref heads/feature` publishes them to heads/feature, where they stay; this command then writes heads/main without them, or `prikk uncommit <id>` takes the newest commit back and leaves your files` (`adopting heads/main` and `creating heads/main` for the others; five paths, then `and N more`; while a switch or checkout is marked interrupted `uncommit` refuses too, so the sentence names `seal` alone and `publishes them to <owner>, where they stay; run this command again after it, and it writes <branch> without them`). `prikk bundle preview --adopt` reports the same refusal as `adoption-refused` (the existing id) where it said `would land`. A queue that holds no path the command changes (a file created and deleted again) is not refused; `sync seal`'s batch needs an empty queue and is unchanged. Both ways out work from that state: `seal --ref` then the command goes through, and `uncommit <id>` then the command goes through with the file still on disk. JSON is unchanged (prose on stderr, exit `1`).
- **`error: precondition not met: repository mutation is blocked by incomplete ref publication; run verify/doctor and use signer-backed seal retry`, for every state that is not a completable lead:** before, one sentence naming no command (`signer-backed seal retry` is not one), printed by every writer and, for five commands, for **every** state including the two it could name (`rollback-draft`, `trust maintainer add` and `remove`, `doctor --discard-damaged-commits`, `--restore-queue-target` and the repair verbs went round the one function that names a state). After, each state says what it is and the command that clears it, measured (the command was run from the state and the next writer went through): **a damaged pointer index:** `run \`prikk doctor --rebuild-pointer-index --plan-only\`, then \`prikk doctor --rebuild-pointer-index\``; **a seal that stopped after it published:** `run \`prikk seal --allow-no-audit\``; **a completable lead:** `run \`prikk ref complete <ref>\`` (as before); **a pointer that names a RefState the repository does not hold:** `<ref> names RefState <id>, which this repository does not hold; no command repairs a missing RefState in place:` and the sound-copy sequence `verify` and `doctor` print for a damaged ref log; **a log record carrying a legacy time:** says so and that no command edits signed bytes in place; **anything else** (a log that leads the pointer, a lead the rule refuses): `run \`prikk verify\`, which names the way out of this state`. **Candidate debris keeps today's text** until step G2b decides what clears it. The prefix `precondition not met: repository mutation is blocked by …` is unchanged for every state; the error is the same variant.
- **`prikk commit` and `prikk seal --ref <other>` when the active queue belongs to another branch:** before, `active WAL is owned by heads/other; requested ref heads/main` (and `… requested seal ref is heads/main`), naming nothing. After, the same opening, then `: \`prikk uncommit <newest id>\` takes the newest commit back and leaves your files (the next commit onto heads/main then authors them), or \`prikk seal --allow-no-audit --ref heads/other\` publishes them to heads/other` (`commit`: while a switch or checkout is marked interrupted `uncommit` refuses, so only the seal is named), and `: \`prikk seal --allow-no-audit --ref heads/other\` seals that queue onto heads/other` (`seal`). Both measured: `uncommit` then `commit` goes through; `seal --ref <owner>` exits `0`.
- **`prikk trust maintainer remove` and `trust maintainer`'s help, and `verify`/`doctor` after a key is removed:** removing the key that sealed history makes `verify` fail (exit `1`) for everything it sealed, `PRIKK-TRUST-PUBLICATION-UNTRUSTED` once per object; re-adding the key with its original public key restores it (measured on 0.58.0; unchanged). Said now: the help line reads `Revoke one MAINTAINER key: everything it signed stops verifying until it is added back with its original public key`; a successful removal prints a second line (`everything it signed stops verifying (\`prikk verify\` lists it); \`prikk trust maintainer add --key-id <id> --public-key <hex>\` with its original public key restores it`; no count, the command does not read history); and the way-out heading for `PRIKK-TRUST-PUBLICATION-UNTRUSTED` is `a publication's signing key is not adopted` (it was `a publication signature did not verify`, which is false there: the signature verifies, its key is not adopted), with the sentence adding that a removed key's signatures stop counting and adding it back restores them. A signature that truly does not verify (`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`) keeps the old heading. No finding id changes. The docs say it (`security-setup.md`, `integrity-recovery.md`).
- **`prikk commit`, `prikk branch switch` and the producers' (`merge --into`, `archive`/`bundle import --adopt`, `branch create`) clean-worktree refusals, when the worktree holds a change of yours and its record is stale** (after `commit --ref <x>` and a `seal`, the record names `<x>`): before, `commit` refused as stale naming `branch switch`, the switch refused `the worktree is not clean against <branch>: <file> (modified); commit it, or restore those files, before switching`, and `commit` is what had refused: a circle in which no sentence named a command that gets out. After, each of the three says the two ways that work, both run end to end: `this worktree was last written from <x>, so a commit onto this branch refuses until it is brought up to date, and for your change to <file> that needs a clean file: keep a copy of your change, restore the file with \`prikk cat --path <file> --ref <block> --output <file> --force\`, run the switch, then put your change back; or commit it where the worktree was last written, \`prikk commit --ref <x>\`, then \`prikk seal --allow-no-audit --ref <x>\``. The first leaves the change on your branch; the second puts it on `<x>`. Said only when the record holds a block and no queued commits (the block `cat` reads is then what the worktree was written from). The existing words of each refusal are unchanged and come first.
- **`prikk doctor --rebuild-pointer-index` (plan and run) over a fork** (the pointer index names one signed RefState and the ref log another, both at the same sequence and both chaining to the same record; made by local damage, or by pointer index and log from two copies): before, exit `0` and `restored from the log: <ref> (RefState <id> was stale, behind the log)`, then the pointer index rebuilt, so the RefState the pointer named was dropped and `verify` read clean. After, exit `1` in both modes, nothing written: `<n> ref(s) have a pointer that names a RefState the ref log does not hold, at a sequence the log already has (a fork: …); a rebuild would drop the pointer's RefState as if it were stale, and no command resolves a fork in place: <ref> (pointer RefState <id>); restore a sound copy …` and the sound-copy sequence. The shapes the rebuild accepts are unchanged: a log that leads the pointer (the pointer an earlier record of the log, or absent), a damaged newest pointer record, a lead that fails the rule.
- **The way out `verify` and `doctor` print for `PRIKK-VERIFY-REF-DIVERGENCE` when the ref log leads the pointer index** (`format-2 ref log leads the authoritative pointer`, `format-2 ref pointer is missing while committed log history exists`): before, `no command resolves a pointer/log divergence in place (a pointer rebuild would only reproduce it) … <sound copy>`, which was false for these two shapes (measured: the rebuild clears them). After, `run \`prikk doctor --rebuild-pointer-index --plan-only\`, then \`prikk doctor --rebuild-pointer-index\`: the ref log is ahead of the pointer index, and the rebuild re-derives the pointer index from the log (it refuses a pointer the log does not hold, and a pointer more than one transition ahead, naming the sound copy)`. The other divergences keep their sentence. The write-path refusal for the same state names the same two commands (`the ref log is ahead of the pointer index for <ref>; run …`); for a pointer the log does not hold, or two transitions ahead, it says `run \`prikk verify\`, which names the way out`, and `verify` names the sound copy.
- **A RefState the repository does not hold, at every command that reads it** (about thirty sites: `log`, `checkout`, `branch switch`, `branch create`, `tag create`, `merge`, `seal`, `commit`, `rollback-draft`, `sync`, `bundle`, `archive`, …): before, thirty sentences (`missing RefState object for heads/main: <id>`, `ref heads/main RefState <id> is missing`, `ref <r> points to missing RefState <id>`, …), none naming anything. After, one: `integrity error: <ref> names RefState <id>, which this repository does not hold; no command repairs a missing RefState in place: restore a sound copy of the sealed history: …` (a received ref says `run \`prikk received remove <name> --plan-only\`, then …` instead). The `integrity error:` prefix is kept where it was. `verify` prints its own way out for the state, `a ref's pointer names a RefState this repository does not hold: no command repairs a missing RefState in place (…`doctor --repair-index` and `--rebuild-pointer-index` do not restore an object that is in no container…)`, in place of the rebuild's.
- **A path in a command a sentence prints** (the `prikk cat --path <file> --output <file> --force` of the stale-record refusals): quoted when it needs it (a space, a quote, a shell metacharacter): single quotes on a POSIX shell, double quotes on Windows. A path that needs none is printed as before.
- **`prikk commit`'s `refusing to commit: <ref> is now at …, and this worktree was last written from …` when only the queue differs:** before, `heads/feature is now at Block X, and this worktree was last written from Block X` (the live side never counted its queue, so the two read alike), naming `prikk branch switch heads/feature`, which itself refused. After, `heads/feature's queue holds N commit(s) this worktree was not written with: it is now at Block X with N queued patch(es) folded on top, and this worktree was last written from Block X; …; run `prikk seal --allow-no-audit --ref heads/feature` to publish the queue, then run `prikk branch switch heads/feature` to bring the worktree up to date, then commit again`. A refusal where the queue is empty reads as before (the live side with no queue is then the whole truth).
- **`prikk worktree-status` (text) when the worktree is behind the ref's queue, the queue adds a file it lacks, and no sealed block moved:** before, `worktree: behind <ref> (<n> file(s) it added since this worktree was last written from it are not here yet; not a deletion); run `prikk branch switch <the current branch>` …`, which blamed the sealed block for a file the queue added and named a switch that refuses. After, `worktree: behind <ref> (its queue holds N commit(s) this worktree was not written with, adding <n> file(s) not here yet; not a deletion); run `prikk seal --allow-no-audit --ref <ref>`, then `prikk branch switch <ref>`, to catch up`. The prefix `worktree: behind <ref> (` is kept, `--format json` is unchanged (`"behind_ref"` as before), and the line when a sealed block moved, or when the queue adds no file the worktree lacks, reads as before.
- **Every command, when `.prikk/FORMAT` is absent or empty** (exit `1`, **unchanged**; `--format json` prints the same text error line, as before): before, `error: i/o error: required root-relative file is absent: FORMAT`, or, for an empty marker, `error: integrity error: the repository format marker .prikk/FORMAT holds "", which is not a format number this version reads …`; neither named a command. After, for a `.prikk` that holds only what a killed `init` leaves: `error: precondition not met: the format marker .prikk/FORMAT is absent|empty: an `init` did not finish here: `prikk init` finishes it`; for anything else: `error: integrity error: the format marker is lost (.prikk/FORMAT is absent|empty): `prikk format upgrade` verifies the repository and writes format 8 (prikk before 0.57.0 does not open format 8); or restore a sound copy of the sealed history: …`. The prefix moves from `i/o error:` to `precondition not met:` or `integrity error:` in the first case, and stays `integrity error:` in the second.
- **`prikk init` over a repository whose marker is absent and that holds more than an `init` creates:** before, exit `0`, `initialized Prikk repository`, and the marker written as the current format (8; 7 from 0.45.0 to 0.56.0), over a repository that may be format 6 or 7, unverified; after, **exit `1`** with the second sentence above, nothing written. **Over an empty marker with nothing else in `.prikk`** (what a killed `init` of an earlier release leaves): before, exit `1`, `refusing to initialize an existing Prikk repository that is none of formats 6, 7 and 8`; after, exit `0`, the marker written.
- **`prikk format upgrade` over a marker that is absent or empty on a populated repository:** before, exit `1`, `i/o error: required root-relative file is absent: FORMAT` (or the empty-marker sentence); after, exit `0`: it takes the writer lock, runs `prikk verify`'s own check, and writes format 8 through a temporary file and a rename, printing `repository format: the format marker was lost; the number it held is not known, and the repository is now format 8`. It claims no earlier number. A failed verification refuses, writing nothing, and names the sound-copy sequence (`prikk verify` cannot run without the marker). Over an unpopulated `.prikk` it refuses, naming `prikk init`. `--format json`: `format upgrade` has none.
- **`prikk unlock`** opens a repository whose marker is lost, so that the lock a killed `format upgrade` leaves can be cleared by the command its refusal names.
- **`prikk doctor --recovery-restore <run> [--plan-only]`, for a step that replaced a file whose bytes are now neither the saved ones nor the written ones** (an `uncommit`, `--discard-damaged-commits`, `--rebuild-pointer-index` or `--restore-queue-target` killed part-way through its rewrite of `worktree.baseline`, the commit witness, a pointer-index slot or `ref-name`; or an ordinary write after it): before, the plan line `<file> has changed since the repair wrote its bytes` (the repair had not finished writing them); after, `<file> holds neither the bytes the repair saved nor the bytes it wrote`. The restore refuses, as before: exit code and prefix unchanged.
- **`prikk setup` over a directory that already holds a repository** (exit `1` and prefix `precondition not met:` **unchanged**): before, `… already holds a repository; to use your existing keys here run `prikk trust maintainer add` (see `prikk key public`), or pick a different directory for a new project`, a command with no arguments; after, `… to use your existing maintainer key here run `prikk trust maintainer add --key-id <id> --public-key <hex>`, or pick …`, spelled out from the key directory (a key id and a public key are not secret); with no usable maintainer key, `make one with `prikk key generate --out <path>`, then run … with them`. **A directory that holds nothing yet but what `init` creates and its baseline** (no key adopted, nothing committed or sealed: what a killed `init`, or a `setup` killed before it adopted a key, leaves): before, the same refusal (exit `1`); after, **exit `0`**, `this repository holds nothing yet (no key adopted, nothing committed or sealed): setup finishes it (<path>)`, then the ordinary output: `init` completes, whole keys are reused, a missing one is made (a key directory with one whole seed is not refused there), and the maintainer key is adopted.
- **`commit`, `seal`, `setup`, `key generate`, `key public`, `key status` and every other reader of a seed, for a seed or key-id file a killed `setup` or `key generate` left part-written** (exit `1`, prefix unchanged; `key status` exits `0` as before, prints a new `detail:` line, and its `reason` stays `undecodable` / `missing` / `key-id-file-mismatch`; `--format json` is unchanged): before, `author.seed must be 64 hex characters, got 0`, `refusing to overwrite an existing file: a new seed needs both … to be absent`, `author signing is required: no seed at …. Create one with `prikk key generate --out …`` or `… holds key id , but the seed … derives …`, none naming what to do; after, `<file> holds N bytes, not a whole seed (64 hex characters and a newline), as an interrupted setup or key generate leaves it; if this key never signed anything (a new install), remove `<seed>` and `<key-id>` (prikk never deletes a key file), then run the command again; if it did sign, the seed is damaged: restore it from your backup (key id <id>, in `<key-id file>`), and removing these files loses that key's name` (the same for a part-written key-id file, and for a key-id file with no seed beside it, which says `no key exists here`; **a seed that is not hex or not 64 characters** says what is wrong and `restore it from your backup`, and never advises removal; the sentence says what was checked, not who did it, because no mechanism tells a seed a kill left short from one that signed and was damaged later). A whole pair is still refused as `refusing to overwrite an existing file`.
- **Every writer, when a file or a directory is left in `.prikk/refs/tmp`** (a ref pointer candidate from from the publication path RFC 102 Stage 4 retired, or any stray file): before, `error: precondition not met: repository mutation is blocked by incomplete ref publication; run verify/doctor and use signer-backed seal retry` (exit `1`) from `commit`, `seal`, `tag create`, `branch create/close`, `merge`, `uncommit`, `trust maintainer add/remove`, `rollback-draft` and `doctor`'s repair verbs, while `prikk verify` exited `0` with a warning. After, none of them refuses: the file is debris no version writes, and nothing reads its bytes. The one refusal left is a legacy pointer candidate for a ref whose lock another running command holds: `precondition not met: another command is publishing <ref> (pid N, from its lock); run this command again when it finishes`. A directory, or a symbolic link, there refused too (`integrity error: unexpected non-file in ref candidate directory: refs/tmp/<name>`, with no command that removes it); it no longer does: no writer reads `refs/tmp`.
- **`prikk verify` and `prikk doctor` for a non-file entry in `refs/tmp`** (`stage refs: failed: integrity error: unexpected non-file in ref candidate directory`, exit `1`, **unchanged**): before, the one way out was `a verification stage did not complete` (`restore a sound copy of the sealed history`), which is wrong for an empty directory. After, a second line, `way out [a non-file entry remains in refs/tmp]`: for an empty directory, the two commands of `--remove-ref-candidates`; for a directory that holds something, a symbolic link or anything else, `no prikk command removes it: prikk never wrote it, and nothing in prikk reads it. Look at what it holds, then remove it yourself`. `doctor`'s recommendation for the failed stage names the same.
- **`prikk verify` and `prikk doctor` for `PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`** (still a warning, exit `0`, the finding id unchanged): before, no `way out` line and a recommendation (`the candidate is kept for inspection; doctor does not infer ownership or remove it`) that named no command. After, `way out [a ref pointer candidate remains in refs/tmp]: run \`prikk doctor --remove-ref-candidates --plan-only\`, then \`prikk doctor --remove-ref-candidates\`: …`, and `doctor` recommends the same.
- **New: `prikk doctor --remove-ref-candidates [--plan-only]`.** Takes the active lock and the lock of every ref a decodable candidate names, in sorted order, refusing (never waiting) at a running holder; reads `refs/tmp` again under them; saves each file's bytes in the recovery log, then removes it. `--plan-only` prints what it would remove and writes nothing. **It also removes an empty directory there** (no bytes, so nothing is saved, and the plan says so); a directory that holds something, a symbolic link or anything else makes it refuse, naming the entry, before it touches anything. It runs alone (a usage error, exit `2`, with any other repair or recovery flag). A repeat prints `no ref pointer candidate remains`. `prikk doctor --recovery-restore <run>` recreates a removed file where nothing is, and finishes an interrupted recreation (a file that is empty, or holds the first bytes of what was removed, which is what a restore leaves when it stops between creating the file and writing it) by writing it whole, and **no byte already there is changed**; a file with any other bytes at the path is not overwritten. The recovery log gains an entry kind, `remove`, written as a version-2 frame: 0.58.0 counts such an entry as written by a newer prikk (`--recovery-list` says so, it is not damage) and lists and restores every other entry as before; its `--recovery-clear` removes the whole log, including those.
- **`prikk verify` and `prikk doctor` for `PRIKK-VERIFY-REF-DIVERGENCE` when the pointer leads the ref log by one transition that the retained evidence does not prove** (the queue names the ref but is not the leading Block's patches): before, `no command resolves a pointer/log divergence in place (a pointer rebuild would only reproduce it)`, which is false for this state (measured: the rebuild drops the lead and the repository is whole again, the lead's objects stay unreached). After, the way out says `prikk ref complete` refuses it, names `prikk doctor --rebuild-pointer-index --plan-only` (which names the lead it would drop), says the run drops that lead, and, when the plan refuses, that no command repairs it in place, with the sound-copy sequence.
- **No `--format json` document changes in 0.59.0.** No field is added, removed or retyped, no value set changes, and no exit code changes, in any of the 22 forms (compared on the 0.58.0 and the 0.59.0 binaries over 48 captured states of them). The text outputs above are the changes a program may read.

### Fixed — a lock whose holder was exiting at the moment `unlock` or a waiting command looked was reported as "a field of the holder record is missing or could not be read"

The lock judge checks that the holder's pid exists and then reads `/proc/<pid>/stat` (and `status`, for a zombie). A holder reaped between the two failed the read (`ESRCH`; a zombie whose `status` was gone) and was judged **"a field of the holder record is missing or could not be read here"**, which is false: the process was gone. `prikk unlock` answered "cannot be judged" and refused to clear a lock whose holder had just died until it was run again, and a command waiting for a lock (0.59.0) refused with the wrong reason. **Both Linux windows now read as gone, and every platform's "could not read it" is asked once more whether the pid still exists**; a live pid whose field is really unreadable still reads as unreadable. Measured at the kernel: killed and reaped children judged in a loop were judged unreadable 121 times in 300 before, and never now (it has been so in every release since the judge reads `/proc`; it errs on the safe side, so nothing was ever cleared wrongly).

### Fixed — `prikk setup --author-seed-out/--maintainer-seed-out` into a directory that does not exist started what it could not finish

`prikk setup <repo> --maintainer-seed-out <dir>/m.seed` with `<dir>` missing printed `initialized Prikk repository at …` and then failed (`failed to create <dir>/m.seed.key-id: No such file or directory`), leaving a `.prikk` with no maintainer key adopted (a second `setup` finishes it, so nothing was lost). **It now checks, before it writes anything, that the directory of each seed path exists and is a directory**, and refuses with exit 1 and nothing written. `prikk key generate --out` into a missing directory already wrote nothing; its sentence named `<path>.key-id` and now names the path given, in the same shape. prikk still does not create the directory: where a secret lives is the user's choice. **The same check refuses a directory that exists but cannot be written** (on unix: `access(dir, W_OK | X_OK)`, by the real user id; a directory at mode 500 or 600), with the operating system's words and a `chmod u+wx <dir>` to type; before, `setup` printed `initialized …` and then failed with `Permission denied` on the key-id file. (The flags shipped before 0.59.0.)

### Fixed — a reader or a writer read the ref stores at different moments while another command published

A defect in every release before this one, measured on the released 0.58.0. A publication makes three stores durable in a fixed order (the RefState object, the ref's pointer, its log record). The commands below read two or three of them with no lock, in an order that let a publication land between the reads, and read a healthy repository as damaged or as an incomplete publication. They now read in the reverse of the order a publication writes (the ref log, then the pointer index, then the object index), so each read is at least as new as the one before it. This section is extended as the rest of the sites are fixed.

- **`verify` and `doctor` read the pointer index after their object scan.** `local-tag-trust` (and the reachability walk) read it again, up to the whole run later. They now take one view first (log, pointer index, then the object snapshots), and every stage uses it. Beside a 300-claim `sync seal` (the external reviewer's script): 54, 61 and 120 of 400 `verify` runs failed on disk, and every run (8, 7 and 8) on tmpfs; now 0 of 400 on disk in three runs, and 0 of 7, 7 and 6 on tmpfs.
- **The write-path precondition read the pointer index, then the log.** A first-ever publication of a ref landing between them was a log record with no pointer, and was refused as incomplete without the second read a pointer lead gets. It reads the log first, and a log record with no pointer entry is read again before it is judged.
- **Every command that reads a ref's pointer and then looks up an object it names** (about thirty sites: the commands above, `commit`, `merge`, `branch switch`, `sync seal`, `uncommit` and the patch-set digests). The object handle they opened before the pointer was read (a snapshot or a write session is a point in time) lacked the RefState, or the Block, that a publication had just made durable. The pointer is now read first and the handle opened after it, where the command opens its own; where a caller opened the handle first, an id the pointer named is looked up once more in a view taken after the pointer read before it is called missing (a hit costs nothing, and takes no lock).
- **The queue side.** `verify` and `doctor` read the queue (the WAL, the ref-name metadata and the commit witness) at three moments, the whole object scan apart, and RFC 166's classification reads a mixture no writer leaves as damage. The three are now read together until a read leaves them unchanged, before the ref log, the pointer index and the object snapshot; the stages that compare the snapshot with newer state (the Block containers, the queue's patches, the lifecycle cache, another session's queue) look an id up once more in the live index before calling it missing. A queue between a `seal`'s publish and its drain is asked of the active lock: only a holder that appears to be running is in flight.
- **`decide` judged a lead by whether it persisted, and read the pointer before the log (a defect there since 0.58.0's F2).** A `tag create` racing a `sync seal` could be refused with `repository mutation is blocked by incomplete ref publication; run verify/doctor and use signer-backed seal retry` for a healthy repository (running it again worked), and `verify` could report `PRIKK-VERIFY-REF-DIVERGENCE`. It now **judges a lead by its identity** and reads the log first.
- **A lead is now identified by its RefState id** (what `decide` judges). A lead that is gone is finished; a lead that is a different one on the second read is a publisher running (a crash cannot change a pointer); the same lead whose holder appears only at a second holder read is in flight; the same lead with no running holder at either read is interrupted. `ref complete`'s plan, `verify` and the writers' precondition use this one judgement.
- **A tag's object was visible before its ref's lock was taken.** `tag create` and `sync adopt-tag` wrote the Tag, signed, then took the ref's lock inside `publish`; `sync tags` and `adopt-tag` read "a Tag is held and no ref targets it" as **received**, a meaning and not a moment, and listed a tag being created here (and `sync tags` failed with `integrity error: missing Tag object: <id>` for a Tag whose container record was written and whose index entry was not yet, 256, 277 and 277 times in 25 s on disk). The creating command now takes the ref's lock first and publishes under it (the lock order `publish_locked` already had: the ref's lock, then the object store); a reader that finds such a Tag asks that lock and then the pointers again, and reads the Tag's name from its own container scan.
- **`verify` and `doctor` called a Block that a running `seal` had written "left behind".** An object written after a run read the ref view and not yet published is reached by nothing; the warning's "no command removes them yet" is false of it. While another process holds the active lock (and for an object published by the time the run asks again) the text form prints the in-flight finding instead.
- **The refusal rewrite, `ref complete`'s plan and a `commit`'s baseline** made the same two reads in the same order, and now read in the same new one.

### Fixed — a command that writes the worktree changed, on disk, a path an active queue holds

A defect in 0.56.0, 0.57.0 and 0.58.0 (0.55.0 did not write a queued edit, deletion or rename over the disk, and kept a queued new file). `branch switch` judges which files it may overwrite or delete against the worktree's record, and since 0.56.0 (the record outlives the pointer) that record is read whichever branch it names; `commit --ref heads/<b>` writes it with `heads/<b>`'s queue folded on top. So the queue's files counted as the branch being left's own, the worktree read clean against them, and the switch replaced or deleted them with the sealed target's bytes, exit `0`. Nothing was lost from the repository (the commits stayed queued), but the files on disk were: `uncommit` then left the work nowhere a user would find it, and `doctor --recovery-restore` re-queued it without writing a file and refused once one other commit was made. The switch now refuses before any write when the target's queue holds a path it would change (the paths come from the queue's own operations, a rename's old and new path both; an operation whose path cannot be named counts as every path the switch would change), and `commit` and `worktree-status` no longer say a worktree is behind a sealed block when only the queue differs (see Output changes). The same reading made `merge --into <the current branch>`, `archive import --adopt`, `bundle import --adopt` and `branch create <the current branch> --from …` do the same with a queue owned by *another* branch (the record names that branch with its fold), and they now refuse by the same rule, through one function (`queue_held`), before the first write (see Output changes). A queue's owner is never the branch these commands move (they already refused that), so the rule is: no command that writes the worktree changes, on disk, a path that an active queue holds, whichever branch owns the queue.

### Fixed — a refusal named a command that does not exist

`repository mutation is blocked by incomplete ref publication; run verify/doctor and use signer-backed seal retry` ended on an idea, not a command, and was the one sentence for every state that blocks a publication (0.58.0 named `prikk seal --allow-no-audit` for one of them). Each state now says what it is and names the command that clears it, measured, or says plainly that none exists (see Output changes); `rollback-draft`, `trust maintainer add`/`remove` and `doctor`'s repair verbs, which never went through the function that names a state, do. The two owner-mismatch refusals name the commands that work from there, and the key-removal heading no longer says a signature did not verify where its key is not adopted.

### Fixed — `prikk doctor --rebuild-pointer-index` called a fork stale and dropped it

A defect in every release that has the verb (0.49.0, RFC 165 R5). The rebuild told a pointer that is *behind* the ref log from one that is *ahead* of it by comparing update sequences, on the argument that one ref has at most one RefState per sequence. A fork breaks that: two signed RefStates at one sequence, the pointer index naming one and the ref log the other. The rebuild read the pointer's as "stale, behind the log", rebuilt the index from the log and said so, leaving the dropped RefState an unreached object while `verify` read clean. A repair that changes the meaning of the repository, and says something false about it. It needs a fork (local damage, or a pointer index and a ref log from two copies), not a remote sender. The rebuild now restores a pointer entry from the log only when the entry's RefState is one of that ref's log records, and refuses any other, naming the sound copy.

### Fixed — a `setup` or `key generate` killed while it wrote a key left a torn key file that broke every repository of that user

A defect in every release with `setup` (RFC 135) and `key generate --out`, found by the real-kill sweep and measured on 0.58.0. A key file (the seed, and the `.key-id` file beside it) was **created, then written**: a kill between the two left an empty or part-written file in the user's key directory (`~/.config/prikk`), not in a repository. **Every later `commit`, `seal` and `setup`, in any repository of that user, then refused**, naming nothing (`author.seed must be 64 hex characters, got 0`; `refusing to overwrite an existing file: a new seed needs both … to be absent`). **And `setup` over its own half-made repository** (a kill after `init` began) **refused**, `already holds a repository; … run `prikk trust maintainer add``, a command that cannot work before the keys exist and has no arguments in the sentence; the way out was deleting `.prikk` and the key files, which nothing said. **Reach:** a kill (`kill -9`, power loss, a closed terminal) during the first key creation on a machine, or during any `key generate --out`; in that case the seed was never whole, so no key was made from it and nothing was signed with it (the sentence now printed does not assume it: a short seed that did sign is damaged, and is restored from a backup). **Now:** each key file is written to a temporary created `0600`, synced, and published by a **no-replace rename** (`renameat2(RENAME_NOREPLACE)` on Linux, `renamex_np(RENAME_EXCL)` on macOS, `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` on Windows), the parent synced; a file that is there is **never replaced**, on any path; a kill leaves a key file absent or whole (at most a `<name>.tmp.<pid>.<n>` beside it). The key-id is still written before the seed, so a kill leaves a key-id with no seed, which is loud and named, not a seed that silently signs under the shared legacy id. A key file an earlier release left short is described by one sentence in every reader of a seed, with both branches (a new install: remove the pair; a key that signed: the seed is damaged, restore it from your backup, and removing the files loses the key's name); `prikk` still never deletes a key file. `setup` over a directory that holds nothing yet finishes it.

### Fixed — `prikk init` labelled a repository whose format marker was missing, and a killed `init` could leave a marker no command opened

Two defects in the same place. **(1) The label.** `init` over a repository whose `.prikk/FORMAT` was gone wrote the current format as its marker, unverified and without a word, whatever the repository was: a format-6 repository relabelled 7 (0.45.0 to 0.56.0, from the code) or 8 (0.57.0 and 0.58.0, measured on 0.44.0's and 0.55.0's repositories), which the older prikk then refuses (`unsupported format version: 8`), contrary to the rule that re-running `init` never upgrades one. Nothing stored was harmed, and `verify` stayed clean; the label was. **(2) The torn marker (found by the real-kill sweep).** `init` created the marker exclusively and then wrote it (since 0.36.0): a kill between the two left an empty marker. Every command, `init` included, refused it, and nothing named a way out (`the repository format marker .prikk/FORMAT holds ""`, ordinal 221 of 228). **Reach:** (1) needs the marker removed by something outside prikk; (2) needs a `kill -9` or a power loss inside `init`, one syscall wide, and loses nothing on a fresh repository (deleting `.prikk` was the way out). **Now:** `init` finishes over an unpopulated `.prikk` (every entry one `init` creates, each file empty or holding the bytes `init` writes, nothing else) with the marker absent or empty, writing the marker last through a temporary file and a rename; over anything else it refuses and writes nothing, and every command's sentence for an absent or empty marker names the command that works (`prikk init`, or `prikk format upgrade`, which verifies and writes format 8 and claims no earlier number). A kill inside the marker's write leaves it absent, at most with a `FORMAT.tmp.*` that is ignored.

### Fixed — a file or a directory left in `.prikk/refs/tmp` blocked every writer for good

A defect since RFC 165 R2 (2026-10-01). RFC 102 Stage 4 (2026-08) stopped writing ref pointer candidates, so nothing creates a file in `refs/tmp` and nothing reads one, and `verify` calls it non-authoritative and exits `0`. The write-path precondition kept refusing on one, only because a test suite was tied to the check, with a sentence that named no command, and no command removed the file. The writers no longer refuse on it (except while a running command could be publishing the ref a candidate names), and `prikk doctor --remove-ref-candidates` removes it, saving it first (a directory there blocked every writer too, with no command at all; it no longer blocks one, and an empty one is removed by the same verb).

### Fixed — `prikk doctor --recovery-restore` refused for good after its own appending write was interrupted

A defect in every release with the recovery log (0.49.0 to 0.58.0). A restore of a repair that cut a tail off a file (`--repair-wal-tail`, `--repair-tails`, `--repair-pointer-index-tail`, `--discard-damaged-commits`' WAL cut, `--cancel-import`) puts the removed bytes back by appending them. If that append stopped part-way, the file was longer than the repair left it and shorter than before it, and running the restore again refused with `the source is <n> bytes; the repair left <m>` and wrote nothing: the repair could not be undone. Measured on the published 0.58.0 with the torn state built directly (50 bytes cut, 20 back: `restore refused: a condition does not hold`). **It needs a write to stop part-way, which a kill at a syscall boundary cannot do:** a power loss, or a `SIGKILL` that lands inside one `write` of more than a page. The restore now recognises that state by its bytes (the bytes before the offset are the ones the repair left, and the bytes after it are a prefix of the removed bytes), appends the rest, and finishes; **it only extends the file, and no byte already there is changed**. Any other state still refuses, and says why. A restore of a `replace` entry (an in-place overwrite, then a truncate) is not changed.

**The figures in the `### Changed` entries below are steps:** each compares a build with the commit before it, at the load of its day, and so may differ from 0.58.0 against 0.59.0; the release as a whole is measured under `### Security` (`sync seal`) and was measured again on the candidate against the published 0.58.0 binary.

### Changed — a Linux release binary's hash no longer depends on the directory it was built in

The shipped 0.58.0 Linux binary held nine `/home/runner/.cargo/registry/…` strings and 65 `/rustc/<commit>/…` ones, so the same source on the same `rustc` gave a different hash at a different `CARGO_HOME` (and, as RH1 measured then and did not repeat for the release, with the `rust-src` component installed), and the Release page's `reproduce with:` command reproduced the build, not the hash. The Linux release builds (`x86_64` and `aarch64`) now run with three `--remap-path-prefix` flags (the registry under `CARGO_HOME`, the toolchain's source, the checkout), printed by `scripts/reproducible_rustflags.py`; the runner's home directory is no longer in the shipped bytes, and `.build-info.txt` records the flags. Measured on `x86_64-unknown-linux-gnu` only: builds at three checkout paths, three `CARGO_HOME`s, with and without `rust-src`, gave one hash. Repeated for the release on the candidate (no `rust-src` variation): five builds at three checkout paths and three `CARGO_HOME`s gave one hash; without the flags three `CARGO_HOME`s gave three hashes and two checkout paths gave one. The Release page's appendix gives the exact command and the comparison (the `prikk` file inside the archive against the rebuilt binary, since the archive's own bytes carry file times), says the two values are equal **for `x86_64-unknown-linux-gnu`**, says that `aarch64-unknown-linux-gnu` is built with the same flags and **its rebuild has not been measured** (with the command to check it), and says plainly that the macOS and Windows binaries are built at the runner's own directories, so a rebuild gives the same program and not the same bytes. A different `rustc` gives a different binary, and the page says that.

### Changed — a publication no longer walks the whole ref log, and a command keeps a summary of it instead of its decoded records

A `sync seal` claim walked the whole ref log three times: the publication precondition decoded every record's `RefUpdate` (twice, and once more inside the publication), and the publication's own classification copied the ref's whole subsequence and decoded it again to check the chain. Measured on 0.58.0, those walks were 53% of a 10,000-claim `sync seal` in planeter's fixed shape (31.6 of 60 s), growing with the log, and the decoded records a command kept were about 1.4 KB per sealed block. A command that holds a lock now keeps, per ref, what those two questions ask of the log: the newest record's ids and envelope, how many records the ref has, whether its chain is sound to the tip (every record names the ref, chains to the one before, carries `update_seq == position + 1` and `created_at == 0`), and whether any record carries `created_at != 0`. It is built from one whole read of a clean log and extended by what was appended, under the same staleness protocol as before (one `stat`, the last record, the tail). **It fails closed:** any doubt (nothing kept, another file, a changed last record, a damaged or torn tail, a payload that does not decode, a chain that is not sound) is the whole walk, with the refusal text it always had; a test runs every state the case tables name (a sound log, a torn tail, a lead, a damaged interior record, another ref's records between, a duplicate record, an out-of-sequence record, a payload that names another ref, an empty log, a log another process extends between two uses) both ways and requires the same decision and the same text. Linux and macOS only (Windows keeps nothing, as before). **Output is byte-identical** (the block, blob, ref-state, ref-log and pointer-index containers hash the same before and after), and no exit code, finding or sentence moves. Measured on the same artifacts, the same machine, old build against new (CPU seconds, at a load average of 9 to 21 from other work): **planeter's fixed shape, 10,000 claims: 56, 62 and 60 s → 27, 40 and 28 s, 36 → 24 MiB peak `VmData`; the growing shape, 5,000 claims: 25, 23 and 27 s → 15, 19 and 15 s, 21 → 16 MiB.** The walks are no longer in the claim: what remains of the time is the claim's own derivation and, in the growing shape, the state root, which is quadratic in a tree that gains a path per claim and is a property of the format.

### Changed — `sync seal` reads the stored claims its batch needs, not every stored claim

A `sync seal` batch decoded every recognition claim the repository had accepted, kept them all and indexed them three ways (about 1 KB per stored claim for the life of the batch), in a repository that may hold far more accepted claims than the batch seals. The two checks that read them need much less. The order-ambiguity check skips every claim that names none of the patches of the claim being sealed, so it reads only the stored claims that name a patch of a batch claim; the parent check reads a claim only through the block it is about, for a parent that is neither in the ref's history nor held. A batch now reads the claim container as one stream (frame by frame, twice: the patches of its own claims, then the payloads of the claims that name one of them), keeps **one small entry per stored claim** (its id, and where its record is, under its block) and the payloads of the claims the checks read, with the two lists in each payload shrunk to their length, and reads any other claim's payload from its record only when a parent check asks for it. **Meaning is kept:** the first record of a claim held as several records (format 7) is the claim, the first claim for a block is the one the block resolves to, a claim whose patches the batch was not read for is checked against the whole container, and a test runs generated claim sets (overlapping patches in both orders, claims about one block, duplicate records, parents held and unheld, chains several deep) both ways, requiring the same decision and the same refusal text. **Output is byte-identical** (the containers hash the same before and after in every shape measured). Measured on the same artifacts, old build against new (peak live heap, counted by an allocator probe; CPU seconds at a load average of 4 to 24 from other work): **a repository holding 10,001 accepted claims, then a batch of 100: 35.9 → 30.3 MB (−16%), 33 → 27 MiB `VmData`, 0.6–0.7 s both** (the stream still reads the container once); planeter's fixed shape, 10,000 claims in the batch (the case with nothing to skip): 21.7 → 21.2 MB, **23, 23, 23 s → 20, 21, 21 s**, from a faster lookup of a claim by block; the growing shape, 5,000 claims: 14.5 → 14.3 MB, 15 s both. The saving is bounded by what is *not* in the batch: about 560 bytes per stored claim beyond it.

### Changed — a `sync seal` batch checks each claim's parents in linear time, not quadratic

The parent check (a claim builds on blocks the ref's history must reach) walked every claim's whole ancestry again for each claim: a claim's parent is the previous claim's block, which the receiver does not hold, so the walk went through that claim to its parent and on to the root. Counted on planeter's 10,001-claim chain, **50,015,000 steps (n²/2)**, most of the CPU `sync seal` still took. It now remembers the blocks it **proved reached**, and only those (a block that is not reached is never remembered: a claim sealed later can make it reached). A proof stays true for as long as the ref's history only grows, which it does within one batch (each Block the batch publishes adds its patches and itself), so the memory is the batch's own and **fails closed**: it is dropped when the ref moved under the batch (the history is then walked afresh, and what was proved against the old one is forgotten), when a claim is sealed from disk instead of from the plan, when the batch is abandoned and when the claims are read again; a test moves the ref back under a plan and requires the claim to be refused as the walk refuses it, a generated-claim-set test runs the check with and without the memory over a history that grows step by step and requires the same decision for every parent of every claim, and a chain batch's step count is asserted linear (30, 60 and 90 claims take 114, 234 and 354 steps). **Output is byte-identical** (the containers hash the same before and after). Measured on the same artifacts, old build against new, CPU seconds under a quota at a load average of 2 to 8 from other work: **planeter's fixed shape, 10,000 claims: 23, 20 and 21 s → 6, 6 and 6 s (−71%)**; the growing shape, 5,000 claims: 14, 15 and 14 s → 13, 11 and 12 s (what is left there is the state root, quadratic in a tree that gains a path per claim and a property of the format). Peak memory is unchanged (24 MiB and 15 MiB `VmData`).

### Changed — an object's record is appended in its two pieces, so `sync accept` and `bundle import` hold one object's worth less

An object's container record is a 50-byte header and its body. The writer built the whole record in one new buffer (a copy of the body behind the header), and hashed it in a second (the preimage, a copy again), only to append the buffer. It now builds the header alone, hashes the body **where it lies**, and appends the two with one `writev` on the `O_APPEND` descriptor (Linux and macOS; Windows keeps the single buffer, behind the trait's default). A short write loops as `write_all` does; the length before the append is still read from the same descriptor; there is still one file sync. **The bytes on disk are the same, no format moves:** every container of the fixed (1,000 claims) and growing (500 claims) `sync accept` + `sync seal` shapes, and every file under `.prikk` after each, hashes the same on the old and the new binary, and the whole real-kill sweep (46 tests) has every `SWEEP` line identical, X 0. The checksum function is the reader's as well, so a container read hashes the body in place too (the same digest).

**Measured** (one 100 MiB object, peak RSS, three runs each; `sync accept` on the published 0.58.0 binary against the release candidate, `bundle import` on the previous commit's build against this tree's): **`sync accept` 4.04 → 3.06 and `bundle import` 4.06 → 3.06 times the object** (one object less, as the change is; the two writers of a received record and the one of a local record share the append). **`commit` stays 5.06 times, and `seal` 2.07:** their peaks did not move: nothing the append added was what set them, and what does is not touched here.

### Changed — a writer waits a few seconds for a lock or a publication whose holder is running

Every lock is an exclusive create, and a create that found the name taken refused at once, so two commands that overlapped (a `sync build` or a `tag create` beside a `sync seal`) stopped one of them, and a `sync seal` stopped partway had to be run again. **A writer now waits, up to 5 seconds, for a lock or a ref publication in flight whose holder appears to be running (the judge `prikk unlock` uses), and for nothing else:** not a holder that does not appear to be running or cannot be judged, not a body that stays incomplete for more than 250 ms (a body being written gets that long), not a lock this process holds. `PRIKK_LOCK_WAIT_SECONDS` sets the bound (a whole number of seconds from 0 to 300; `0` refuses at once; **any other value never makes a stop wait**: a stop that would have waited refuses at once and its refusal ends `(not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "<value>")`, and the variable is read only when a wait would begin); `verify`, `status`, `doctor`, `unlock` and `compact` never wait. Waiting writes nothing. **Two waiters cannot wait for each other:** a command waits only for a lock that ranks after every lock it holds in the one fixed order (active, ref, pointer index, ref log, received index, trust policy, object store), read from a record `lock.rs` keeps of what is held; the one inversion in the code, `archive import` (its container locks, then the active lock), is therefore refused at once, as before, while a `sync seal` waits for the object store it wants (`concurrency-locking.md`, "Waiting for a holder that is running").

**Measured** (a release build of this tree, `sync seal` of 300 claims racing a `sync build` loop and a `tag create` loop, three runs each; `PRIKK_LOCK_WAIT_SECONDS=0` is the previous behaviour): `sync seal` completes in **1 round (before: 8 to 46)**, lock conflicts **0 (before: 14 to 90)**, `sync build` refused 0 times (before: 1 to 6 a run), `tag create` refused for a lock conflict or a publication in flight 0 times (before: 12 to 21); the block and RefState ids are identical to a clean receiver's and `verify` and `doctor` exit 0 in all six runs. Syncs are unchanged (the wait adds none), and an uncontended command takes the same path as before.

### Changed — a lock file keeps its body's sync and no longer syncs its directory

A lock file was created with three syncs (its body, the directory at the create, the directory at the removal), 5.7 acquisitions a claim of a `sync seal`. **It now makes one: the body's.** The exclusion between running commands is the exclusive create itself, in the operating system's own directory, and it needs no disk: after a power loss no holder is alive, so what the disk kept of a lock cannot let two writers in, and nothing reads a lock left behind as evidence that an operation was interrupted (`concurrency-locking.md`, "What a lock is, and what a power loss leaves", has every reader and the table). A power loss can leave a lock absent, with its whole body (`prikk unlock --yes`), or, rarely, with an empty one (`--force`): each is a state a killed process already leaves. The body's sync stays so that a lock whose name reached the disk keeps its whole body and `--yes` stays the way out. Windows already ran this way. **The format of a lock, and every sentence, exit code and finding, are unchanged:** the same session on the old and the new binary (24 commands, a stale lock, an empty one, a refusal and their clearing) prints byte-identical output once the ids, which carry a time, are masked.

**Measured:** `sync seal` of planeter's fixed shape, 2,000 claims, on a disk (btrfs on LUKS): **50,054 → 26,878 syncs (25.0 → 13.4 a claim; file syncs 26,813 both, directory syncs 23,241 → 65), 333.7 s and 349.5 s → 177.8 s and 163.7 s** (the disk's latency moved between runs, 6.5 to 7.8 ms a sync, so the counts and the times are given together). `commit` of five files 37 → 33 syncs, `seal` 58 → 42. On tmpfs the time does not move. The real-kill sweeps' totals fall by the syncs removed (`seal` 105 → 89, `sync seal` 188 → 154), because `fsync` is one of the syscalls the driver kills at; every sweep's classes still hold and `X` is 0.

### Added — a guide: an author proposes, the receiving maintainer seals

`docs/src/guide/propose-work.md` takes one person's changes into another person's repository without lending a key: the author's repository seals under **its own** maintainer key (`setup --author-seed-out --maintainer-seed-out`, with `key status <repo>` reading `binding: matches` as the witness), the maintainer runs `sync have`, `sync accept`, reviews `sync pending`, `show` and `extract --claim`, and re-seals under their own key with `sync seal --claims`. Every command in it was run on a release build, with its output kept. Its rules: **never run a command that reads your maintainer seed in a repository someone else wrote or handed you**; never run `setup` for an author repository in the maintainer's key directory without both seed-out flags; the separation is an operating-system boundary, not a prikk check; the bundle route is not for proposals. It records that a design for how a repository's trust changes is proposed in RFC 172 (nothing in it is built). No code or output changes.

### Added — `prikk doctor --remove-ref-candidates [--plan-only]`

A new repair mode of `doctor`: it removes the files (and an empty directory) a ref publication of an earlier release left in `.prikk/refs/tmp`, saving each file's bytes in the recovery log first; `--plan-only` previews it and writes nothing; `prikk doctor --recovery-restore <run>` puts a removed file back. It is the way out of the defect described under **"Fixed — a file or a directory left in `.prikk/refs/tmp` blocked every writer for good"**, which has the cause; what it takes (the locks, in order), what it refuses, and the recovery log's new `remove` entry kind are under Output changes ("New: `prikk doctor --remove-ref-candidates`"), and the usage is in `commands.md`.

## 0.58.0 — 2026-11-18

### Security

- **`sync accept` held the artifact several times over, so a peer's artifact could drive its memory to 4–7× its own size.** Measured on 0.57.0: 606 MB for one 100 MiB file, 411 MB for 105 MB of one-MiB objects, 52 MB for 7.4 MB of 10,000 small patches; the default bound on an artifact is 256 MiB, so at the default a received artifact could take 1.5 GB (measured: one 250 MiB object, 1,505 MB). **Affected:** 0.57.0 (measured), and every earlier release that has `sync accept` (from reading the code; not run). **No advisory. Action: upgrade,** or lower `PRIKK_EXCHANGE_MAX_BYTES` and `--max-object-bytes` to what you accept from a peer. **0.58.0 bounds the memory by the largest object, not by the artifact, and does not remove the cost of one large object:** it reads the artifact twice, one object at a time, and peaks at about four times the largest object (the object store's write path, as `bundle import` does) plus about 650 bytes per object carried. A 100 MiB file peaks at 405 MB (was 606 MB); an artifact of many small objects at 12–16 MB (was 52–411 MB); **one object at the default 256 MiB bound still takes about 1 GB** (measured: one 250 MiB object, 1,005 MB). Lower the bounds if that is too much.

### Upgrading

- **A script that passes `prikk unlock --lock <path> --yes` from a container, a sandbox or a shared drive now refuses (exit `1`) where it used to clear the lock.** `--yes` and a typed `yes` clear a lock only when its holder "does not appear to be running"; a holder whose liveness is *unknown* (another PID or time namespace, another machine, a body still being written) is refused like one that appears running, naming the reason and `--force`. `--force` is the deliberate form. A lock written by 0.56.0 or earlier is *unknown*, so it needs `--force` too.
- **`prikk sync accept` takes the repository's active lock before it validates the artifact**, not only before it writes: a second writer (a `seal`, a `commit`, a forge's `sync seal`) meets `lock conflict` for the whole accept, about 0.3 s longer at 10,000 patches (the lock is taken 0.3 s earlier; the accept itself takes about a minute), next to the writes the lock already covered. The write order and exit `1` for a write error are unchanged.
- **A `commit` refuses a history that does not replay** where it used to author on it, and **a command refuses, with nothing published, when a directory it had open under `.prikk` was moved while it ran** (Linux and macOS): in both cases run `prikk verify` and, for the second, run the command again. See Output changes.
- **If you call the `prikk-store` library (this changes its public API):**
  - `require_seal_batch_parents_reached` is no longer a root export: open a plan with `plan_seal_batch` (or `SealBatchPlan::open`) and call `SealBatchPlan::require_parents_reached`. `require_nothing_in_the_way_for_seal_batch` takes the `SealBatchPlan` where it took `ref_name` and `ordered_claim_ids`.
  - `BundlePreviewReport` (`import_adoption`), `BundleImportReport` (`adopted_history_note`) and `ArchiveImportReport` (`adopted_history_notes`) gained fields and already were `#[non_exhaustive]`. `QueueEnumeration`, `BundleImportAdoption` and `AdoptedHistoryNote` are `#[non_exhaustive]` from the start (read them field by field; do not construct them). `AdoptionRequest` and `SealBatchPlan` are not: the first is an input built by a struct literal, as `BundleAdoption` is, the second has private fields.
  - New: `accept_exchange_artifact_streaming` (`accept_exchange_artifact` keeps its signature and buffers), `preview_bundle_adopting` and `AdoptionRequest`, `plan_seal_batch` and `SealBatchPlan`, `enumerate_queue` and `QueueEnumeration`, `AdoptedHistoryNote`, `BundleImportAdoption` and `report_sync_calls_if_requested`.

### Output changes

- **`prikk unlock --lock <path> --yes` (and a typed `yes`) on an *unknown* holder:** before, exit `0` and `cleared: <path>`; after, exit `1`, the lock untouched, and `precondition not met: whether the process that took <path> is still running cannot be established (<reason>) -- refusing to clear its lock. --yes does not clear a lock whose holder's liveness is unknown. --force clears it anyway, at the risk of corrupting what that process is writing. …`. The refusal of a holder that appears running is unchanged in meaning and now shares its `--force` sentence. The `unlock` help line says "appears running or whose liveness is unknown".
- **A command that meets a ref's pointer leading its log while the publisher is still running** (`commit`, `seal`, `sync seal`, `merge`, `branch`, `tag create`, `sync adopt-tag`, `ref complete`): before, exit `1` with `repository mutation is blocked by an interrupted publication for tags/t1: … run `prikk ref complete tags/t1``; after, exit `1` with `another command is publishing tags/t1 (pid N, from its lock); run this command again when it finishes` (and `ref complete`: `tags/t1 is being published by another command right now (pid N, from its lock); run this command again when it finishes`, where it printed a plan and then `lock conflict … run prikk unlock`). A publisher that is gone keeps the old words, and adds `(the lock it took is still on disk: its holder does not appear to be running: …)`.
- **`prikk verify` / `prikk doctor` over the same state:** before, `PRIKK-VERIFY-REF-POINTER-LEADS-LOG`, `verify` exit `1`; after, a new id `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT`, `info`, `verify` exit `0`; its line is printed (`ref-publication [PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT]: …`) and `ref publication issues: N` does not count it. `POINTER-LEADS-LOG` keeps its id, severity and meaning for a publisher that is gone or cannot be judged. `archive export` still refuses in this state.
- **`prikk status --format json` after a `seal` that stopped after it published:** before, exit `1` with `integrity error: lifecycle replay: … node_id is already live`; after, exit `0`, the queue's patches listed, and `queue.already_sealed` set to `{"block_id": "<id>", "route": "prikk seal --allow-no-audit"}` (`null` for an ordinary queue; an addition within `status-report-v1`). Plain `status` is unchanged.
- **`prikk doctor`, same state:** the way-out heading reads `a seal stopped after it published, before it cleaned the queue`; it read `a ref's pointer and log disagree`, above a finding that said they agree.
- **`prikk uncommit`, same state:** the refusal ends `the queued patches are already sealed in block <id>; run `prikk seal --allow-no-audit``; it ended `use signer-backed seal retry`.
- **`prikk doctor` / `prikk verify`, an empty queue with a leftover `ref-name`:** `doctor` prints `info [PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS]` (and `…-MALFORMED-DEBRIS`, `…-ACTIVE-SESSION-…`) where it printed `warning`, with the recommendation `nothing to do: the next `prikk commit` replaces it`; `verify` prints `note: active WAL ref metadata exists but the active WAL is empty; the next `prikk commit` replaces it` where it printed `warning: … is empty`. The ids are unchanged. Both exit `0`, as before.
- **`prikk seal` with nothing queued:** the same message and exit `1`, and now `.prikk` is byte-identical afterwards.
- **`prikk sync seal` re-run after a stop that left the worktree behind the ref:** a new line, `finishing the interrupted materialization of <ref>: an earlier run published it and was stopped before it wrote the worktree`, before the existing `materialized into the worktree: …` line; before, no such line, and the worktree stayed behind.
- **`prikk archive import --adopt` / `prikk bundle import --input … --adopt`, a branch whose history does not replay to the state roots its Blocks sign:** a new stderr line after the report, `the imported history did not replay cleanly at block <id>; run `prikk verify``, in both output formats (the import still exits `0`, as before; `--format json` on stdout is unchanged). Nothing is printed for a history that replays cleanly.
- **`prikk extract` refused for want of an admitted snapshot** now ends `… pass --allow-full-replay to read it anyway, or run `prikk verify` once so this repository records the history it confirms`; the rest of the refusal is unchanged.
- **`prikk bundle preview` lists every refusal `bundle import` of the same delivery would raise, and takes `--adopt` and `--allow-non-fast-forward`:** before, an author-key conflict, an admission refusal (the signature-count bound, an AUTHOR signature that does not verify), the store's own refusal and every `--adopt` refusal read clean in the preview and refused in the import, and the two flags were not accepted; after, `import_refusals` in `bundle-preview-v1` carries them, in the import's order and with the import's sentence, under four new ids: `author-key-conflict`, `adoption-refused`, `admission-refused`, `store-refused` (the existing `rollback`, `diverged`, `does-not-connect` and `forged-publication-signature` are the import's own `refusal-v1` ids and are unchanged). With `--adopt` the report also carries `import_adoption` (`null` otherwise: an addition within `bundle-preview-v1`), and the text form a line `bundle import --adopt of this delivery would land: <ref>`. `bundle import --format json`, its exit codes and its sentences are unchanged. The `bundle preview` help line lists both flags and carries a note on what a preview does not run.
- **`prikk sync accept` while another command holds the repository's active lock:** before, a refused artifact (an invalid signature, a missing blob, a digest mismatch) was refused with its own reason even then, because validation took no lock; after, `accept` takes its lock after reading the artifact's structure and before validating anything, so a second writer meets `lock conflict` for the whole accept, validation included, and an artifact that is refused for its content is refused only once the lock is held. Nothing is written by a refused artifact, as before.
- **`prikk sync accept` of a truncated artifact:** the refusal reads `unexpected end of patch-exchange artifact: …` where it read `unexpected end of record`. Structural refusals (magic, counts, a frame over `--max-object-bytes`, trailing bytes) now come before any object is decoded, so an artifact with a bad frame and a bad trailer says the trailer.
- **A command that finds a directory under `.prikk` it had open was moved or replaced while it ran** (Linux and macOS; every command that publishes, and `sync accept`'s claim and tag writes): before, it wrote into the moved directory and exited `0`; after, exit `1` with nothing published and `error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published; run the command again, and `prikk verify` to see what it left behind`.
- **A `commit` that edits a text file in a history that does not replay to the state roots its Blocks sign** (a repository whose record of replay-verified Blocks does not cover that history, such as one that received it before 0.58.0): before, the commit was authored on top of it; after, exit `1` with `error: integrity error: the history does not replay cleanly at block <id> (<reason>); run `prikk verify``, and nothing is recorded.
- **`prikk sync accept` of an artifact file that changed between its two reads:** a new refusal, exit `1`, `integrity error: patch-exchange accept: object <id> changed between validation and writing -- <done> of <total> objects were already written, each validated and admitted before being written; re-running the same accept once the file is stable will complete it`; before, the file was read once and the case could not arise.

### Fixed — a publication in flight was reported, and refused, as an interrupted one

A defect in the released 0.57.0, measured there: a ref's pointer is written before its log record, and a command that read the two while another command's `tag create` (which takes no active lock) was between them found the pointer leading the log and refused as if the publication had been interrupted: `commit`, `seal`, `sync seal`, `merge`, `branch` and `tag create` stopped with `repository mutation is blocked by an interrupted publication … run `prikk ref complete``, and `verify`/`doctor` reported `PRIKK-VERIFY-REF-POINTER-LEADS-LOG` (exit `1`) for a healthy repository. With `tag create` in a loop beside a `sync seal` of 301 claims re-run 400 times, 275 such refusals were counted on 0.57.0 (171 on the previous build), and `ref complete` of that state failed on the live lock with advice to `prikk unlock`, which refuses a live holder. The command that finds a lead now judges the ref's lock holder (the judge `prikk unlock` uses) before it answers: a holder that appears to be running is a publication in flight, and the command says so and refuses without writing (it does not wait); a holder that is gone, cannot be judged, or no lock keeps the interrupted-publication answer. `verify` and `doctor` report the in-flight state as information. Nothing about what makes a real interrupted publication block is relaxed: a torn ref-log tail, which another ref's append would bury into damage `ref complete` cannot remove, is still refused repository-wide.

### Fixed — a repository that received its history paid the whole history on every commit

A defect in the released 0.57.0, measured there: after `archive import --adopt` or `bundle import --adopt`, a `commit` that edits a text file read the whole history from the store, **twice**: 42 MB per commit at 21 MB of content and 210 MB per commit at 105 MB, on every commit (the source repository's own commits read 0.1–0.6 MB); with a binary tip only the first commit paid, once. A receiver had never replayed the history it received, so its record of replay-verified Blocks (`cache/replay-verified-blocks.v1`, the record `verify` and `seal` write) was empty and nothing could anchor; a `verify` (525 MB read at 105 MB) or a `seal` ended it, silently. An adopting import now walks the adopted branch's history once, with the check `verify` and `seal` make (it recomputes each Block's state root), and records what it confirmed in that same record; for a repository that received its history earlier, or whose import stopped before it recorded, the first text-editing `commit` does the same walk in place of the replay it used to make. Measured on a text-tip receiver (archive and bundle, 21 MB and 105 MB): the first commit reads 20 MB and 37 MB (the blocks after the nearest checkpoint, once), the second and third read 0.1 MB and 0.4 MB; the import reads one more time the content from the store (+21 MB, +100 MB; at 105 MB a bundle import takes 3.22 s instead of 3.14 s, the median of 7, on an idle disk; on a busy one 11.1 s against 11.5 s, so it is not slower). `prikk extract` of an adopted branch works on the first call instead of refusing, and a bare `prikk diff` reads 37 MB instead of 105 MB until the receiver's first commit builds its lifecycle cache (then 0.3 MB, as on the source). `tree`, `cat` and a two-point `diff` still read the whole history on every call, in every repository.

### Fixed — the readings around a `seal` that stopped after it published

Each of these is a defect in the released 0.57.0, measured there: the state is made by putting back a pre-seal copy of `.prikk/active/default/{queue.wal,ref-name,witness}` after a sound seal (the state a `seal` killed after it published leaves; the queue is exactly the patches of the Block the ref points at), and the build is measured on the same repository (the rows are in the part 0b report).

- **`status --format json` exited `1` with an integrity error in a repository that has none.** It replayed the queue over a tip that already holds it. It now enumerates the queue over the published Block's parent, which is the state the queue was authored against, recognises the state with the predicate `verify` uses (one function, not a copy), and names it in `queue.already_sealed`.
- **`doctor`'s heading named the wrong state** (the cleanup-pending state shared the `a ref's pointer and log disagree` heading with the legacy-log leads). It has its own heading.
- **`uncommit` named nothing typeable for this state** (`use signer-backed seal retry` is not a command). It names `prikk seal --allow-no-audit`, and the Block.
- **`seal` with nothing queued wrote before it refused**: it removed the empty session's stale `ref-name`, then exited `1` (`active WAL has no patch records to seal`). It refuses before any write; the leftover file is the `info` above, replaced by the next `commit`.

### Changed — `sync accept` reads the artifact twice, one object at a time, and its memory follows the largest object

Measured on the released 0.57.0 (release builds, `sync accept` into a fresh repository): peak memory was 3.9–4.2 times the artifact for an artifact of many small objects, 7.0 times at 10,000 patches, and 5.8 times for one 100 MiB file. `accept` held the whole file, then every object decoded, then two more copies of every object for the signature admission step. It now reads the file twice, as `bundle import` does: the first pass validates and admits each object and keeps only its id, its place in the file and a digest, and the second writes each object after checking that it is the one the first pass validated (a file changed between the passes is refused before the changed object is written). Peak memory, 0.57.0 and before this change, then after: 100 one-MiB objects (105 MB) 410 MB, then **11.7 MB** (the same as `bundle import`); 26 and 52 MB of one-MiB objects 110 and 210 MB, then 11.9 MB; 10,000 small patches (7.4 MB) 52 MB, then 16 MB; one 25 MiB file 156 MB, then 105 MB; **one 100 MiB file 606 MB, then 405 MB** (`bundle import`'s own figure: memory follows the largest object, about four times its size, the store's write path, not the artifact). Beyond the largest object it holds **about 650 bytes of heap for every object the artifact carries** (measured with a counting allocator: 13.0 MB of heap at the 20,052 objects of the 10,000-patch artifact, which is the 16 MB above and not a 12 MB floor; about 350 bytes of it is `accept`'s own bookkeeping, about 275 the object store's in-memory index, which `bundle import` holds for the same objects). The artifact is read at most twice, and the bytes written and file and directory syncs are unchanged. A named pipe cannot be read twice, so it is read once into memory (up to `PRIKK_EXCHANGE_MAX_BYTES`), as `bundle import` does. Every refusal keeps its message; the order in which an artifact with several faults is refused is the order it was (digest, key conflicts, closure, signatures, claims, tags, then admission), except that a structural fault is now found before an object's own fault (see Output changes).

### Changed — `bundle import` and `bundle preview` run one decision

Before, the preview ran its own, smaller walk and answered "clean" for deliveries the import then refused. Now `bundle import` and `bundle preview` run one function over the delivery: the import runs it under its locks, raises the first refusal it lists and applies the rest; the preview runs it with no lock, writes nothing, and lists them all. `bundle preview` takes `--adopt` and `--allow-non-fast-forward`, and answers for the import that follows with the same arguments; it reports what the first pass of the import raises, against the repository as it reads it now (not the second pass's per-object checks, and a writer between the two can change the answer). `--adopt` on a preview does not read your signing seed: it takes the key id you have configured and judges it from the adopted keys; `bundle import`, which signs, proves the id is the seed's. The import now collects every refusal before raising the first: a refused delivery costs a few more signature verifications. Memory is unchanged for the import (flat, about 12 MB) and for the preview (it follows the content: 108 MB for a 100 MiB bundle, 158 MB for 150 MiB). **The preview is about twice as slow on large bundles** (a 100 MiB bundle 0.16 → 0.33 s, a 150 MiB one 0.25 → 0.50 s; alternated runs on the release builds, one machine), because it now reads and admits every frame as the import's first pass does. `bundle verify` keeps its own lean walk; two walks remain, stated in the reference.

### Changed — the durability page says which test holds which crash point

`docs/src/reference/durability-recovery.md` gains a table under it: for each crash point the page states a behaviour for, the test that holds it by name, the kind of test (a real kill, an injected failpoint, a hand-built byte state, a unit test), and the platforms that run it, with a paragraph on what each kind proves and what it does not, the crash points no test holds, and the sentence that **no real-kill test runs on Windows**. It is not a crash matrix. `release-policy reference-check` now fails if a cited test no longer exists, is `#[ignore]`d, or does not run where its row says: the platform column is derived from the test's `cfg` and from `ci.yml`'s whole-workspace test jobs, and the gate refuses, rather than assumes, anything it cannot read. It checks that each cited test exists and where it runs, not that it still asserts the property. The paragraph on object publication, which described a no-clobber temp-and-install operation retired in DC-98, is rewritten to the container append the code does. No `prikk` behaviour changes.

### Changed — an adopting import, and a text-editing `commit`, may record verified Blocks

`archive import --adopt` and `bundle import --input … --adopt` walk the adopted branch's history after they publish and write the Blocks whose state roots they recomputed into `cache/replay-verified-blocks.v1`, the record `verify` and `seal` already write (a cache: rebuildable, never a refusal, and it records "this machine recomputed the root", not trust: an anchor is still admitted only for an adopted-key signature and a valid snapshot). A `commit` that edits a text file whose baseline text no stored blob holds, in a repository whose record does not cover that history, makes the same walk and records it. A history that does not replay is named once (above); in `commit`, it is refused naming the Block and `prikk verify`, and nothing is recorded. Nothing else writes the record: `extract`, `diff`, `tree` and `cat` stay read-only, and a `remotes/` landing (nothing adopted) records nothing.

### Changed — `prikk unlock --yes` no longer clears a holder whose liveness is unknown

External review 050 §2 froze real `bundle import` holders with `SIGSTOP` and judged them: the judge never said "does not appear to be running" of a live holder, but in four shapes it answered *unknown* (another PID namespace, a fresh PID namespace judging an outside holder, a time namespace with an offset, a changed machine identity as on a shared drive), and in each `unlock --lock <path> --yes` cleared the lock of the live, frozen holder with exit `0`. An empty `active.lock` (a writer that is starting now: the lock is created, then written) was cleared the same way. 0.57.0 refused only a holder that appears running. Now `--yes` and a typed `yes` (one answer given two ways) clear a lock only when its holder does not appear to be running; an unknown holder is refused with the reason the check gave and `--force` named, before anything is asked or written. See [Concurrency and locking](docs/src/reference/concurrency-locking.md#what-the-three-liveness-words-mean).

### Changed — a leftover `ref-name` beside an empty queue is information

`PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS`, `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED-DEBRIS` and the two `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-…DEBRIS` ids are `info` instead of `warning`, and `verify`'s line is a `note:` instead of a `warning:`. They said no repair was required, which made a warning with no action; the next `commit` replaces the file whether it is sound or malformed (measured on 0.57.0: `commit` exits `0`, `doctor` then reports no debris finding, `verify` exits `0`). The ids keep their spelling, so a consumer that keys on the id sees only the severity move. The `-MALFORMED-DEBRIS` pair was measured separately and carries the same rule.

### Changed — the reference says when `verify --format json`'s `block_seals` is whole

`commands.md` now states it: when `stages` reports `objects` as `evaluated` and `failed_objects` is empty, `block_seals` holds every sealed Block reached from committed state, and a damaged Block is named in `failed_objects` and is not in the list. No field is added and no output changes; a consumer reads both conditions from fields it already has. Measured on this build over one-byte damages (the damaged-Block and ref-log rows also on 0.57.0, by the architect's probe) to the block, RefState, patch, blob, index, ref-log, pointer-index and trust containers: a damaged Block takes the list from 3 to 2, a damaged RefState from 3 to 0 (both listed in `failed_objects`), and a damaged pointer index or trust container leaves `objects` not `evaluated`; the damages that leave both conditions true (the object index, the ref log) leave the list whole.

### Changed — a writer opens each directory once per command, not once per write

While a command holds a lock, the directories its writes pass through (`.prikk`, `.prikk/containers`, `.prikk/containers/<type>`, …) are opened once and their parents synced once, at the first write; every later write under that command's locks reuses the open directory. The durability promise is unchanged (every entry a write relied on is durable before the command exits `0`; a directory the command creates keeps its own sync), and so is the file-sync count of every operation. Measured on Linux with a counter at the sync primitive and `strace -f -e trace=fsync,fdatasync` of the same run, which agree: `commit` of 10 files 89 → 47 syncs, `seal` of 10 commits 186 → 103, `bundle import` of 10 patches 141 → 69 (of 100 patches 1,041 → 429), `archive import` of 10 patches 164 → 81, `sync accept` of 10 patches 121 → 58 (of 100 patches 1,021 → 418), `sync seal` of one claim 95 → 69; the readers' one sync is unchanged. Each patch of an import now costs 4 syncs, all of them file syncs, where it cost 10. On Linux and macOS only: a Windows directory has no sync and a Windows write retains no directory, so there is nothing to reduce there. No output changes.

### Changed — a command refuses, before it publishes, when a directory it was writing into was moved

A directory under `.prikk` that a command has open (see the entry above) can be renamed, replaced or removed by another process while the command runs; the command would keep writing into a directory the repository no longer names and then report success. Before the first write that makes its work visible (a ref publication, a received pointer, `commit`'s queue entry, or the claims and tags of `sync accept`), the command now checks every directory it holds against its path, no-follow from the repository root, and refuses with nothing published: `error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published; run the command again, and `prikk verify` to see what it left behind`, exit `1`. Measured by stopping a real `seal` between its writes and its publish: renaming `.prikk/containers/patch` away, replacing it with an empty directory, replacing it with a symlink, or removing it each refuse and leave the pointer index and the ref log byte-identical; moving an unrelated directory does not refuse. One check per publish, not per object; no change to any command that is not interrupted by such a move.

### Changed — `sync seal` derives a batch once, not once per claim and again for the in-the-way check

`prikk sync seal` used to derive the receiver's state from the ref's tip for every claim it sealed, and, onto the current branch, to re-derive the whole grown batch for every claim again before the first write (the in-the-way check). It now derives the pre-batch state once (anchored at the nearest verified snapshot as before), applies each claim's patches to that one running state in order, and seals each claim's Block with the root that produced; the in-the-way check judges the state the fold ends in. A claim the fold cannot take (a patch that does not apply, a refusal) is sealed from disk exactly as before, with the same message at the same claim; a Block that is a checkpoint is written from the fold's own state. **Output is byte-identical**: block ids, RefState ids, the ref log, the pointer index and `log --format json`, over eight recorded shapes (text edits, large binaries, a merge in the history, renames, several refs, a received checkpoint, a mid-batch refusal, multi-patch claims), and the same artifacts sealed by the old and the new build give the same bytes at 100 MiB of binaries, 250 claims and 1,000 claims. Measured on Linux with `strace` of the same run, on the same artifacts as the 0.57.0 numbers: one 1 MiB binary per block, the first `sync seal` of 20 MiB of history **506 MB → 44 MB of store reads**, of 100 MiB **8,547 MB → 260 MB**; planeter's shape (one small text edit per block), 250 claims 343 MB → 202 MB, 1,000 claims **5,232 MB → 3,112 MB**. The last of those figures also counts the batch now reading the stored recognition claims and the ref's history once, not once per claim (the claim container, 936 MB at 1,000 claims, is now 1.4 MB; the history walk, 388 MB, is 13 MB): a `sync seal` batch holds the two sets, extends the history by each block it publishes, and re-reads the claims only when the claim container has changed (a `sync build` in the same repository stores claims under the object-store lock alone). What remained at 1,000 claims was the object index (1.8 GB, now read as the entry below says) and the ref log and pointer index (1.3 GB), read once per claim; the last two are the next item. fsyncs are unchanged. Peak memory onto a branch that is not the current one is 12 MB at 100 MiB; onto the current branch it is 112 MB (it was 114), because writing the worktree after the last publish holds the tree in memory, which this does not change.

### Changed — a command reads the object index once while it holds a lock, not once per snapshot

`prikk sync seal` opened four object-index snapshots per claim, and every snapshot decoded the whole index, so its index reads grew with the square of the claims (1,826 MB at 1,000 claims, 59% of what the command still read). While a command holds a lock it now keeps the decoded index (Linux and macOS): the first snapshot reads the file, and each later one stats it, re-reads the last record it decoded (a check that the file is still the one it read) and decodes only what was appended since. **It is never older than the file.** Every snapshot and every write decision starts from the file's identity (device and inode) and size: a longer file is read from where the copy ends; a different file (`prikk doctor --repair-index` installs a rebuilt index by rename, as does a writer's own rebuild), a shorter one, or a last record that is not the one the copy decoded is read whole, as before; so is a tail that is damaged or ends in a torn record, which takes exactly the path a fresh read took (a reader scans the containers, a writer repairs the index first). Outside a lock nothing is kept, and the copy is dropped with the last lock released. Output is byte-identical (the nine recorded shapes, and the same artifacts sealed by a build from before this release's `sync seal` work and by this one at 100 MiB of binaries, 250 claims and 1,000 claims). Measured on Linux with `strace` of the same run, planeter's shape, loop alone: the object index **117.5 MB → 0.4 MB at 250 claims and 1,826 MB → 1.4 MB at 1,000 claims** (about 1.5 KB per claim at both), the whole `sync seal` 202 MB → 84 MB and 3,112 MB → 1,290 MB, and at 100 MiB of binaries 246 → 224 MB. No other command reads more of the index than before: `commit`, `seal`, `bundle import`, `archive import`, `sync accept`, `sync build`, `status`, `verify` and `log` read the same bytes (they open a snapshot once, or tail-read it), and `sync seal` of one claim over 400 patches reads 1.3 MB → 0.2 MB. fsyncs are unchanged. On Windows every snapshot still reads the whole index: `std` offers no file identity there.

### Changed — a command reads the ref pointer index once while it holds a lock, not once per publication

A publication read the whole ref pointer index nine times (the publication precondition twice, Rule D's tail check twice, the tip three times, the compare-and-swap, the post-write agreement check), so `prikk sync seal`'s reads of it grew with the square of the claims (599 MB at 1,000 claims, 46% of what the command still read). While a command holds a lock it now keeps the decoded pointer index, the same way it keeps the object index (the entry above): the first use reads the live slot, and each later one stats it, re-reads its last record and decodes only what was appended. **It is never older than the file**: the live slot is resolved from the generation log at every use, so a `prikk compact` or `doctor --rebuild-pointer-index` that switched slots between two publications is a whole re-read of the new slot; a different file, a shorter one or a changed last record is read whole; another command's `tag create` or `sync adopt-tag` (they take no active lock) is seen as a tail. A damaged or torn tail is never kept: the call takes the path a fresh read took. Outside a lock nothing is kept; Linux and macOS only (a Windows command reads the whole slot as before). Output is byte-identical. Measured on Linux with `strace`, planeter's shape, loop alone: the pointer index **37.6 MB → 0.3 MB at 250 claims and 599 MB → 1.3 MB at 1,000 claims** (1.2–1.3 KB per claim). No ref writer reads more of it than before: one `seal`, `tag create` or `branch create` in a repository of 400 sealed blocks reads 0.53 / 0.53 / 0.63 MB of it before and 0.16 / 0.32 / 0.05 MB after; `commit` 0.26 → 0.11 MB; `status`, `log`, `verify`, `bundle export`, `archive export` and `sync build` are unchanged to the byte. fsyncs are unchanged. The ref log, read three times per claim, is the entry below.

### Changed — a command reads the ref log once while it holds a lock, not once per publication

The ref log was decoded three times per `sync seal` claim (the publication precondition twice, the publication's own classification once), 658 MB of reads at 1,000 claims, 51% of what the command still read. It is kept under a lock like the pointer index (the entry above): the first use reads and decodes the file, and each later one stats it, re-reads its last record and decodes only what was appended; another inode, a shorter file, a changed last record or a tail with a damaged or torn frame is read and decoded whole, with the refusals and the recovery a whole read always had (a publication that meets a torn tail does under a lock exactly what it does without one: held by a test that runs both). The ref log has no second slot to resolve: its file is `log-a`. Linux and macOS only. Output is byte-identical (the nine recorded shapes, and the same artifacts sealed by a build from before this release's `sync seal` work and by this one at 100 MiB of binaries, 250 claims and 1,000 claims). Measured on Linux with `strace`, planeter's shape, loop alone: the ref log **41.3 MB → 0.5 MB at 250 claims and 658 MB → 2.2 MB at 1,000 claims** (2 KB per claim). Whole `sync seal`, same shape: **250 claims 202 MB → 6.3 MB, 1,000 claims 3,112 MB → 37 MB** (S1's build read 5,232 MB); fsyncs are unchanged. No ref writer reads more of the log than before (`seal`, `tag create`, `commit`, `verify` and the readers read the same bytes; `branch create` in a repository of 400 sealed blocks 0.53 → 0.18 MB). What remained growing faster than the claims was the `replay-verified-blocks` cache file, read twice per claim (1 MB at 250 claims, 16 MB at 1,000): the entry below.

### Changed — a `sync seal` batch writes the replay-verified record once, and keeps its claims index

`cache/replay-verified-blocks.v1` (the set of Blocks this repository confirmed by replay, which lets a later derivation anchor on one) was read, extended and **rewritten whole for every Block `sync seal` sealed**, so the bytes it read and wrote per claim grew with the claims: at 10,000 claims it was 1,601 MB read and 1,601 MB written, 88% of what the command read. A batch now keeps the ids it confirms in memory (every later claim's derivation sees them) and writes the record once, merged with the record as it is then, when the batch ends; a command that holds a lock keeps the set it read and re-reads the file only when its identity or size changed (Linux and macOS; on Windows each Block's ids are written when made, as before). The record stays a cache: a kill before the write leaves it without those ids (a later run replays instead of anchoring), two processes rewriting it can lose each other's ids and never add one, and an id is only ever one this process confirmed or the file already held. The batch also keeps its claims index (the claims by block, by patch and by id) for the length of the claim set instead of rebuilding it and walking every stored claim for each claim sealed. Output is byte-identical (the nine recorded shapes; the same artifacts sealed by the build of `cb1857d6` and by this one at 100 MiB of binaries, 250 and 1,000 claims, and by the previous build at 10,000). fsyncs per claim fall from 26–27 to 24–25 (the record's atomic replace had two). Measured on Linux, planeter's shape, loop alone, whole `sync seal`:

| claims | store bytes read per claim | store bytes written per claim | fsyncs per claim |
|---:|---:|---:|---:|
| 250 | 25.1 → **20.8 KB** | 7.2 → **3.0 KB** | 26.1 → **24.1** |
| 1,000 | 37.0 → **20.9 KB** | 19.2 → **3.1 KB** | 26.8 → **24.8** |
| 10,000 | 181.1 → **21.1 KB** | 163.9 → **3.8 KB** | 27.0 → **25.0** |

**Re-measured on this release's own build (`strace`, the same method, planeter's shape) against the published 0.57.0 on the same artifact: at 1,000 claims the whole `sync seal` read 4,617 MB, wrote 19.2 MB and made 57,719 fsyncs; it now reads 20.9 MB, writes 3.1 MB and makes 24,868. At 250 claims 5.2 MB read, 0.75 MB written, 6,058 fsyncs; at 10,000 claims 210.5 MB, 38.3 MB, 249,823.** Memory is flat (12 MB at 1,000 claims, 67 MB at 10,000). (The `5,232 MB` in the entries above is the whole `sync seal` onto the current branch, which adds the in-the-way check; the same artifact sealed onto another branch, the loop alone, which is the shape of this table, read 4,617 MB in 0.57.0.)

(Reads and writes of the rest are flat per claim; the writes' slow rise at 10,000 is the pages the workload edits growing by a line per claim.) CPU per claim at 10,000 claims on a CPU-bound run falls 17% (62 s → 52 s of user time); it still grows with the claims, because a publication walks every record of the ref log, which is the next candidate.

### Changed — a stopped `sync seal` finishes the worktree when it is run again

A `sync seal` onto the current branch that was killed after its last claim was published and before the worktree was written left the worktree marked as interrupted. Running it again used to find every claim already sealed, clear the marker, and leave the worktree behind the ref. It now writes the worktree from the ref, as `branch switch <ref>` would, says so in one line, and clears the marker only after the files are written. A file of yours in the way refuses with the path and `prikk branch switch <ref>`, and changes nothing. The dead process's active lock still has to be cleared first (`prikk unlock --lock <path> --yes`).

## 0.57.0 — 2026-11-14

### Upgrading

- **`prikk unlock --lock <path> --yes` against a lock whose holder appears running now exits `1`** with a
  precondition naming the pid and the start time, and leaves the lock; before 0.57.0 it cleared that
  lock. `--yes` and `--force` are no longer synonyms. **`--force` is unchanged:** it clears a live holder's
  lock without asking, exactly as 0.56.0 did. A script that means to clear a live holder's lock (rare, and
  at the risk of corrupting what that process is writing) passes `--force`. A script clearing the lock of a
  crashed writer needs no change: a dead holder, an older prikk's lock and an unknown holder are all still
  cleared by `--yes`.
- **A lock written by 0.56.0 or earlier lists as `unknown`** ("written by an older prikk") until it is
  cleared or its holder finishes; `--yes` clears it as before.
- **`worktree-status`'s listing of a worktree file with a non-ASCII name changed, and `kind` and `authoring` are the contract.** Before this release a
  non-ASCII file not in the baseline was `"kind": "unsupported-path"`. The final shapes, for a file not in the baseline:

  | the name | repository format | `kind` | `authoring` |
  |---|---|---|---|
  | non-ASCII, in NFC (`café.md`) | 8 | `untracked` | `authored` (`refusal: null`) |
  | non-ASCII, not in NFC (`cafe` + U+0301) | 8 | `untracked` | `refused`, the NFC sentence naming its NFC spelling |
  | non-ASCII, either form | 6 or 7 | `untracked` | `refused`, the sentence naming `prikk format upgrade` |
  | contains ZWJ, ZWNJ, a bidirectional control, a noncharacter, a C1 control or another decode-table character | any | `unsupported-path` | `refused`, the sentence naming the character |

  `refused_count` counts the `refused` entries. A consumer that read `unsupported-path` as "a non-ASCII name" must read `authoring` instead, and one that
  matched the old sentence (`this version of prikk does not accept non-ASCII repository paths`) must match `does not accept U+XXXX (…) in a repository path`.
- **A path with a character the decode table refuses is reported by name.** The reading sentence for history is now `<path> contains U+200D (invisible format
  character), which is outside what this version of prikk accepts, and a newer version of prikk may have written it` (it named only the path before); the
  `refusal-v1` id (`outside-version-rule`) and the not-damage classification are unchanged.
- **New repositories are format 8, and what that means for every binary and repository you have (Unicode repository paths).** Format 8 admits a non-ASCII path
  (NFC, authored at `commit`); nothing stored differs from format 7.
  - **`prikk init` and `prikk setup` create format 8.** A repository you already have stays at 6 or 7, works exactly as before for ASCII names, and is **never
    upgraded as a side effect**. `prikk format upgrade` moves a verified format-6 or format-7 repository to 8 in place (one byte of `.prikk/FORMAT`, idempotent on 8,
    no downgrade). prikk suggests it in three places only: when you commit a non-ASCII name, when an artifact needs format 8 to be received, and in the one `verify`/`doctor` warning for a format-6 or format-7 repository that already holds a non-ASCII path. Nothing prompts it for an ASCII-only repository.
  - **An older prikk cannot open a format-8 repository.** Measured on the published binaries: 0.55.0 and 0.56.0 print `error: unsupported format version: 8` and exit
    `1` on every command, and name nothing typeable (those binaries cannot change). Upgrade only repositories that only this release or a later one will touch.
  - **A bundle or archive declares its sending repository's format.** A format-6 or format-7 receiver refuses a format-8 artifact, and any artifact that
    carries a non-ASCII path whatever it declares, before the first write, naming the format and `prikk format upgrade` (`--format json`: `"refusal":
    "repository-format-too-old"`); a declaration this build does not know is refused as `outside-version-rule`, not damage. Sending **to** an older prikk (measured on 0.55.0 and 0.56.0): an archive that declares format 8 is refused
    before any write, **even when it holds only ASCII names**, so an archive exported from a format-8 repository cannot go back to those binaries; they ignore a bundle's
    declaration, so a format-8 bundle with ASCII names only is **imported** by both (measured: `bundle verify` and `bundle import` succeed), and one that carries a non-ASCII path is refused for the path itself. A `sync` artifact declares no repository format, so a format-6 or format-7 receiver's `sync accept` refuses one only when it carries a non-ASCII path; that is harmless, since nothing stored differs between format 7 and 8.
  - **Names:** a non-ASCII name must be NFC (`commit` refuses another form, naming its NFC spelling and never rewriting it); U+200C and U+200D are refused with the
    other invisible format characters (a Persian or Indic spelling or an emoji sequence that needs one cannot be committed; revisited if a consumer asks); two names
    that are one name under Unicode case folding and normalization (`straße` and `strasse`) collide at `seal`, `extract`, every checkout and `branch switch`, a
    deliberate over-refusal. History sealed earlier is never failed for it: `verify` warns once (the sealed-path-collision entry above).
- **A script that tags a received block now passes through the importer's `--adopt`.** `tag create --target <block id>` refuses a block that only a received ref holds, or that nothing reaches, the way `branch create --from <block id>` does: `prikk archive import <file> --adopt` or `prikk bundle import --input <file> --adopt`, then the same command. A block a local branch or tag reaches, and `--target <branch ref>`, are unaffected.
- **`bundle import --adopt` and `archive import --adopt` exit `0` when they cannot adopt a branch** and land it under `remotes/<ref>` with the reason (text: `not adopted: …`; `--format json`: `"adopted": false` and a `"remote_reason"`). A script that must know whether the branch became local reads those, not the exit code.
- **A script that matched `warning: blob <id> …` or `warning: patch <id> …` in `verify` text, or counted `PRIKK-DOCTOR-UNREACHED-OBJECT` for a Patch or a Blob, reads the `unreached content:` line (text), `PRIKK-DOCTOR-UNREACHED-CONTENT` (`doctor`) or `unreached_objects` (`verify --format json`, unchanged: every object with its type).** A Block or a RefState that nothing reaches keeps its per-object warning.
- **A script that read the invocations from the top-level `prikk --help` reads them from each command's own `prikk <command> --help`.** The top-level help is a grouped summary of 63 lines; `prikk help <command>` is the same text as `prikk <command> --help`.
- **A scripted consumer that matched the old archive sentence `malformed persisted data: archive declares repository format …` matches the new text** (`archive declares repository format N, which this build does not know how to read; … so this is not damage`), or reads `"refusal": "outside-version-rule"` under `--format json`.
- **An archive from a release before 0.57.0 carries no `LICENSE` or `THIRD-PARTY-NOTICES` for the installer to place:** the installer says so and installs the binary.
- **If you call the `prikk-error`, `prikk-object` or `prikk-store` library (this changes their public API):**
  - `PrikkError::NonAsciiRepoPath` is now `PrikkError::RefusedPathCharacter { path, character, reason }` (format 8 admits non-ASCII paths, so the variant names the one refused character); `RepositoryFormatTooOld` and `UnknownArtifactFormat` are new variants (`PrikkError` is `#[non_exhaustive]`).
  - `RepositoryFormat` gained `V8`, `BlockStateStatus` gained `UnreachedOutsideVersionRule`, and `GatedOperation` gained `BundleAdopt`; none of the three is `#[non_exhaustive]`, deliberately, so an exhaustive `match` on any of them needs the new arm. **The rule (0.57.0 on):** an enum whose variants a prikk crate renders or gates by exhaustive match stays exhaustive, so that a new variant is a compile error where it must be handled (`prikk` prints every `BlockStateStatus` outcome that way); report structs, and an enum rendered through a method (`LivenessReason`), are `#[non_exhaustive]`.
  - `BlockStateOutcome` (`path_collision`), `HistoryEntry` (`parent_block_ids`, `sealed_by`), `PublicationTrustIssue` (`subject`), `HeldLock` (`liveness_reason`, `recorded_start`) and `ObjectVerification` (`block_sealers`) gained public fields and are now `#[non_exhaustive]`: this is the last break for them, so read them field by field and do not construct them.
  - New public reports and enums (`BlockSealers`, `UncommitPlan`, `SealedPathCollision`, `UnreachedContent`, `LivenessReason`, …) are `#[non_exhaustive]` from the start; match them with a wildcard arm. `BundleImportReport`, `BundlePreviewReport`, `RepositoryVerification`, `BranchSwitchReport` and `ArchiveVerifyReport` gained fields and already were `#[non_exhaustive]`.

### Output changes

- **`verify --format json` (`verify-report-v1`), additive:** `block_seals`, `object_items`, `failed_objects`, `unverifiable_author_signatures`, `publication_trust_issues` (all from what the text always printed), `non_ascii_paths_in_old_format`, `sealed_path_collisions`. `block_seals` and the text's `sealed blocks:` list a Block stored twice once. `unreached_objects` is unchanged (every object, with its type).
- **`log --format json`, additive:** each block gains `parent_block_ids` (as stored, sorted by id; no "first parent") and `sealed_by` (key ids as recorded, not as trusted).
- **`bundle import --format json` and `archive import --format json`, additive:** `landed_as`, `adopted`, `remote_reason`, `materialized_*`. Text: `bundle import --adopt` prints the adopted branch and its materialization, or `not adopted: <reason>`.
- **`bundle preview --format json`, additive:** `import_refusals`; the text prints `bundle import of this delivery would refuse: <id>` per entry, and nothing when there is none. `bundle preview --format json` prints `refusal-v1` documents (`"command": "bundle-preview"`) for the two new format ids.
- **`archive verify --format json`, additive:** `unreached_outside_version_rule`; the text prints `warning: patch <id>: a path in it is outside what this version …` for a patch outside the version rule that no carried ref reaches.
- **`refusal-v1` ids:** new `repository-format-too-old` (a receiver older than the artifact, from `bundle import`, `bundle preview`, `archive import`); `outside-version-rule` now also for a declared artifact format this build does not know (an archive's text no longer begins `malformed persisted data:`); `forged-publication-signature` is also raised for a held Block or RefState (see below); `cat --format json` prints `refusal-v1` documents for every refusal it exits `1` for (`"command": "cat"`; eight ids are `extract`'s, new `path-not-found`; an unpublished current branch is `point-not-found`, as in `extract`).
- **`verify`/`doctor` exit codes:** `verify` exits `0`, not `1`, for a Block this version cannot read that nothing reaches (a `warning: block <id>: state root not verified: …` line; `doctor`: `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE`, a warning). `unlock --lock` exits `1` for a holder that appears running unless `--force` (`--yes` cleared it before). A collision under today's case-folding rule on sealed history is a warning (exit `0`), while `seal`, `extract`, every checkout and `branch switch` refuse it.
- **New `doctor` codes:** `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`, `-LIFECYCLE-CACHE-DIVERGENCE`, `-RECEIVED-REF-DAMAGED`, `-MERGE-BASELINE-DIVERGENCE`, `-ACTIVE-WAL-ORDERING`, `-COMMIT-WITNESS-SUBSTITUTED-EARLIER-RECORD`, `-WORKTREE-RECORD-IGNORED`, `-NON-ASCII-PATH-IN-OLD-FORMAT`, `-SEALED-PATH-COLLISION` (warnings, errors where the entry says so) and `-UNREACHED-CONTENT` (`info`); `PRIKK-DOCTOR-UNREACHED-OBJECT` is now only for a Block or a RefState.
- **`verify`/`doctor` text:** an `unreached content: N object(s) …` line replaces `warning: blob|patch <id> is reached by nothing …`; `way out [<finding>]:` lines; one `warning:` each for a non-ASCII path in a format-6/7 repository and for a sealed tip whose paths collide.
- **Refusal text:** a path with a refused character is written with every non-ASCII character as `\u{..}` (`a\u{200d}b.md`); `worktree-status` `kind` and `authoring` for a non-ASCII name follow the table under Upgrading; a format-8 artifact or a non-ASCII path into a format-6/7 repository is refused naming `prikk format upgrade`; a format-6 repository's refusal of another signer's copy of a stored object now says `prikk format upgrade` moves it to format **8** (it said 7); `sync seal` names the claim, the block its ref does not reach and a way out; `tag create --target` and `branch create --from` name the received ref(s) that hold a block and the `--adopt` that fits.
- **`unlock`:** the listing prints each lock's liveness word with its reason and recorded start time (`unknown` for a lock written by 0.56.0 or earlier); the help names the three words and their page.
- **New command `prikk uncommit <patch-id> [--plan-only]`** (text only; exit 0 done, 1 refused, 2 usage) and **`prikk help [command]`**; `prikk`, `--help` and `-h` print the grouped summary. **`prikk branch switch <the current branch>`** prints `recorded the worktree's baseline for <ref>` when it restores the record. **`prikk doctor --rebuild-caches [--plan-only]`** is new.
- **`cat --output`** writes the recorded mode (0755 stays executable). **`branch create --from <block id>`** is accepted. **`prikk format upgrade`** moves 6 or 7 to 8, and a new repository is `FORMAT` `8`.

Carried from the entries below, as written:

- **`verify` prints a `way out [<finding>]: <sentence>` line for each kind of finding it fails on**, after the
  divergence counts. The sentence is the one `doctor` recommends for the same finding: both read it from one
  function (`prikk_store::WayOut::sentence`), so they cannot disagree. The commit-index and lifecycle-cache lines
  (`commit-index: …`, `lifecycle-cache: …`) added earlier in this release are now two of these lines.
- `doctor`'s recommendations for the findings above changed from "preserve the repository and inspect …" to the
  sentences described under Fixed.

- **A forged signature on an object the repository already holds is now the same refusal as on a new one.**
  `bundle import` of a delivery that re-sends a held Block or RefState with an extra MAINTAINER signature by
  an adopted key that does not verify used to stop in signature admission with `invalid signature: <type>
  <id> carries a MAINTAINER signature by adopted key <K> that does not verify (…) -- refusing the whole
  import, nothing was written`, with no route out, and `--format json` printed nothing. It now raises
  `forged-publication-signature` — the sentence names both possible causes and the route (`prikk key
  generate`, `prikk trust maintainer add`), the error reads `precondition not met: …`, and `bundle import
  --format json` and `archive import --format json` print the `refusal-v1` document with that id. `sync
  accept` meets the same condition with the same sentence. The same condition on an object that is not a
  Block or RefState, and an AUTHOR-signature failure, keep their own sentence and print no document.
- `bundle preview` lists that held-object refusal, first, before a class refusal (the import's order);
  at most one signature entry. Cost, measured on a 130-block delivery the repository already holds (one text file edited at every step, release builds, 20 runs, medians, 0.56.0 against 0.57.0 alternated twice): `bundle preview` about 2.1 → 3.5 ms; `bundle import` of the same delivery about 11–14 ms in both.
- `bundle preview --format json` gains `"import_refusals"` (additive; the schema stays
  `bundle-preview-v1`), and the text form prints `bundle import of this delivery would refuse: <id>` with
  the import's sentence for each entry, and nothing when there is none.

### Fixed — a block this version cannot read, that nothing reaches, no longer keeps `verify` red

In a repository that 0.55.0 let admit a non-ASCII path from an archive, `prikk received remove` made the block unreached but `verify` still failed on its
state root (`PRIKK-DOCTOR-VERIFY-BLOCK-STATE-OUTSIDE-VERSION-RULE`, exit `1`), and no command cleared it (0.56.0 Security note (c)). Such a block is now a warning like every
other unreached object: `verify` prints `warning: block <id>: state root not verified: …` and exits `0`, `doctor` gives the new
`PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE` warning, and the block stays in `unreached_objects`. While something reaches the block it
still fails, and an unreached block whose state root does not verify is still damage. A scripted consumer that counted a failed block-state item for
this case will see it as a warning now. The bytes stay; no command removes them yet. `archive export` of such a repository carries the block's patch (an
archive carries every stored object), and `archive verify` and `archive import` now accept it the way `verify` does: a patch outside the version rule that no
ref the archive carries reaches is held as an unreached object, with a `warning: patch <id>: …` (and `unreached_outside_version_rule` in `archive verify
--format json`), and the receiving repository's `verify` passes. Reached by a carried ref, it still refuses the archive; damage is never held. Before this,
the backup of a repository that `verify` passed was refused by `archive verify` and `archive import`.

### Fixed — `install.sh` no longer creates a shell startup file, and `uninstall.sh` returns the file it edited as it was

Until now `install.sh` created `~/.bashrc` (or `~/.zshrc`) to hold its `PATH` block when the file did not exist, and `uninstall.sh`
removed the block and left the new, empty file; on macOS, where `sh` is bash, that was an extra `.bashrc` after an uninstall. The
installer now adds its block only to a startup file that already exists; when the file is missing, or the shell is not bash or zsh, it prints
the `export PATH=...` line instead. `uninstall.sh` removes the block together with the blank line the installer wrote above it, and rewrites
the file in place, so its mode and any symlink to it are kept (it replaced the file before, which made it mode 600 and ended a link); since an in-place write can be cut short, it keeps a copy of the file beside it (`<file>.prikk-uninstall-backup`) until the rewrite has finished, and if it stops first the copy stays and the message names it and how to put it back. See
[Install](docs/src/guide/install.md#uninstalling).

### Fixed — `verify`'s `sealed blocks:` listed a Block twice when a superseding record carried it

A Block stored twice (RFC 156: another signer's copy merged as one superseding record) was one `sealed-block`
line per stored record in `verify`'s text, so `sealed blocks:` counted it twice. It is listed once, from its
latest record (the one every reader sees), and a later record with no trusted sealer no longer leaves the
earlier record's trusted one in the list. The list is folded at its source in the verification, so the text
and `verify --format json`'s `block_seals` agree.

### Fixed — a damaged commit-index entry made `commit` refuse with `EditText requested for unchanged text`

Measured on 0.55.0 and 0.56.0 (external review 046 §4, reproduced on the 0.56.0 release binary): one
wrong hex digit of a recorded content hash in `.prikk/cache/commit-index.v1`, with the entry's size and
modification time untouched, made `prikk commit` of an **unrelated new file** refuse with `integrity
error: EditText requested for unchanged text`, naming no path and no way out. `verify` exited `1`
(naming the path), `doctor` exited `0` and said nothing, and `status` and `diff` showed nothing;
deleting the cache file cured it.

`commit` now treats an entry that says a file differs from the last committed content as a miss: the
path (which it is about to read to author an edit anyway) is read, re-hashed and the entry rewritten, so
a cache entry no longer makes `commit` fail or author a change the file does not have. The same commit
authors only the new file and leaves `verify` clean. **Unchanged:** `verify` still exits `1` for an
entry that disagrees with the file, because the opposite damage (an entry that wrongly says
"unchanged") is the stat heuristic's accepted residual risk, which `commit` cannot see and `verify`
exists to detect. **New:** `doctor` now reports the same disagreement as a warning,
`PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE` (exit stays `0`: an error would refuse every `doctor --repair-*`
over a file that holds no history), and both `verify` and `doctor` print what to do about it.

### Fixed — findings that named no way out now name one that is true

`verify` failed on damage and `doctor` recommended "preserve the repository and inspect …", which names nothing to
type. Every finding `verify` fails on now carries a sentence that is one of three things, each typed against the
damage in a test: **a command that clears it** (`prikk doctor --discard-damaged-commits` for an acknowledged commit
that is damaged, gone, or an unexplained queue tail; `--restore-queue-target --ref <ref>` for missing, malformed or
mismatched queue metadata; `--rebuild-pointer-index` for a damaged ref pointer index), **the sound-copy sequence in
full** (`prikk setup <new-dir>`, then in it `prikk archive verify <backup>` and `prikk archive import <backup>
--adopt`; typed once in a test, the new repository verifies clean), or **the honest sentence that no command
repairs it in place** — which also says when a command that looks relevant refuses (`--rebuild-pointer-index` over a
damaged ref log, `--discard-damaged-commits` over an earlier damaged record or an out-of-order queue,
`--repair-tails` over interior damage). The three history rows added in this release (merge baseline, substituted
earlier record, queue ordering) get the same correction: their text named a "fresh directory" but not the `setup`
that makes it a repository.

**One damage, several lines.** A damaged block container also fails the ref files whose records name that block
(`verify` prints a stored-object line and a ref-file line). The ref-file sentence recommended
`prikk doctor --rebuild-pointer-index`; typed, it exits 0 with `pointer index already matches the log; nothing
written` and the finding stays — neither a cure nor a refusal. The sentence now has the third, true branch: when
the rebuild writes nothing and the finding stays, the ref names a damaged or missing object (the stored-object
finding listed with it, if any, names it), and no command repairs that in place. A test types the sentence of every
kind of finding each of fifteen damages causes, against a copy, and checks it.

### Fixed — an ignored worktree record could not be restored, and nothing said it was ignored

`.prikk/worktree.baseline` is what lets `commit` refuse a worktree that is behind its branch. When it is
absent, empty, unreadable, or names a Block this repository does not hold, it reads as no record and
that guard is off; `prikk branch switch <the current branch>` was a no-op there, so no command could
turn it back on, and `verify` and `doctor` said nothing (nine silent cells in the architect's crash and
corruption matrix; four of them make the record ignored). Now `prikk branch switch <the current
branch>` writes the record when the worktree is clean against the branch (no tracked file modified,
missing or unsupported, no live rename declaration) and prints `recorded the worktree's baseline for
<ref>`; it changes no file, and when the worktree is not clean it writes nothing, as before. `doctor`
warns with `PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED` (exit 0) naming that command, only when it would
restore the record.

### Fixed — `bundle preview` could read `sound` for a delivery `bundle import` refused

Measured on 0.56.0: a sound tip over a forged ancestor previewed with `tipk: sound (reported, not
trusted)` and exit 0, while `bundle import` of the same file refused (`forged-publication-signature`).
`sealed_by_signatures` covers the delivered tip's sealers only. `bundle preview` now also answers what the
import will do about the delivery's class and its maintainer signatures: a new `import_refusals` array,
in the import's own order — a forged-publication-signature refusal on an object the repository already holds
(met first, in signature admission), the delivery-class refusal (`rollback`, `diverged`, `does-not-connect`;
lifted by `--allow-non-fast-forward`), then a forged-publication-signature refusal on a new Block or RefState
(lifted by nothing), at most one signature entry — each entry produced by the import's own function. `[]`
means neither applies, not that the import will succeed: the list does not cover the same condition on other
object types, an author-key conflict, the signature-count bound, the store's write decision, AUTHOR-signature
failures, or a structurally invalid delivery (which fails the preview itself); `commands.md` names each.
Cost: one Ed25519 verification per signature of each unique Block and RefState, as the import's own check,
plus one stored-envelope read per held Block and RefState.

### Fixed — `doctor` read clean over five findings `verify` fails on

`verify` exits non-zero on eleven conditions; `doctor` was silent on five of them (measured by reading
every field `verify`'s verdict reads against every field `doctor` reads). `doctor` now reports each under
its own code, with the severity the finding deserves — a `warning` where only derived or received state
is affected (the repository-wide `error` that would refuse every `doctor --repair-*` is kept for history):
`PRIKK-DOCTOR-LIFECYCLE-CACHE-DIVERGENCE` (warning), `PRIKK-DOCTOR-RECEIVED-REF-DAMAGED` (warning; the way
out is `prikk received remove <ref>`), `PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE` (error),
`PRIKK-DOCTOR-ACTIVE-WAL-ORDERING` and `PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-EARLIER-RECORD` (errors,
scoped to the `default` active session). A rule now holds over the class: `doctor` reports every finding
`verify` fails on.

### Fixed — `sync seal` onto a branch the receiver does not hold sealed the branch without its earlier files

Measured on 0.56.0: carry `heads/main` (three sealed commits) into a fresh repository with `sync
have` / `build` / `accept` / `seal`, then carry `heads/feature` (a branch of `heads/main` plus one
commit adding `f.txt`) the same way, **without** `prikk branch create heads/feature --from heads/main`
first. `sync seal heads/feature --claims claims.txt` printed `claim <id>: heads/feature was already
fully sealed -- no-op` for the three claims `heads/main` had sealed (false: `heads/feature` did not
exist), then sealed `f.txt`'s patch onto the unborn `heads/feature` as a new root. Every exit code was
`0` and `verify` was clean, and the branch silently lacked its earlier files (`tree`: one entry,
`log`: one block). A claim sealed onto a branch that existed but was behind the history the claim was
made on, or on another line, did the same.

`sync seal` now judges a claim against the target ref's own history. A claim's patches are "already
fully sealed" only when a block reachable from the ref's current tip carries them; a block another ref
sealed does not count. And a claim that builds on a block the ref's tip does not reach is refused
before anything is written, with `error: precondition not met: sync seal <ref>: claim <id> builds on
block <id>, which <ref> does not reach (<ref> has no history yet | is at block <id>) …`, exit `1`,
`.prikk` unchanged, and a way out you can type: `prikk branch create <ref> --from <branch>` when a
local branch holds that history, or, when none does but the claims for that history are already accepted here, those
claims in lineage order, one `prikk sync seal <ref> --claim <id>` each, or the `sync have` / `build` /
`accept` / `seal` commands that carry the branch it belongs to first when they are not held. There is no new `refusal-v1` id (`sync seal` has no
`--format json`). A claims file that carries a branch's whole chain, root first, onto an unborn ref
still seals it claim by claim and now builds the complete branch; creating the branch first
(`prikk branch create heads/feature --from heads/main`) gives the same block ids and tree as the
sender's. The sync guide states the step.

### Changed — new repositories are format 8, and `prikk format upgrade` moves a format-6 or format-7 repository to it

Format 8 is format 7 plus one rule, **a repository path may be non-ASCII**, and exists so older binaries meet such a repository with one clean
refusal instead of a misreading: 0.55.0 read a non-ASCII path as damage (`verify` failed an object, `doctor` advised preserving a healthy
repository) and let an archive carrying one land silently; 0.55.0 and 0.56.0 refuse a format-8 repository at open on every command with
`unsupported format version: 8`, and refuse a format-8 archive before writing anything. Nothing stored differs from format 7: `prikk format upgrade`
(explicit, verified like `prikk verify`, one byte of the `FORMAT` marker, no downgrade) moves a format-6 or format-7 repository to 8 in one step, and
is idempotent on 8. **For a non-ASCII path, prikk suggests the upgrade in three places only:** `commit` (and `worktree-status`, which reports the same decision) refuses a non-ASCII path
in a format-6 or format-7 repository; `bundle import`, `bundle preview`, `archive import` and `sync accept` refuse an artifact that carries one or declares format 8; and `verify` and `doctor` warn once when such a repository already holds one (the next entries). Each names the path, the format needed (8), the format the repository is at, `prikk format upgrade`, and that a
prikk older than this one cannot open a format-8 repository. An ASCII-only repository is never prompted; nothing about it changes except what a new one is
created as. Bundles and archives exported from a format-8 repository declare format 8. See [Release Compatibility](docs/src/reference/release-compatibility.md#repository-format-transitions).

### Changed — repository-path collisions are judged by Unicode case folding over NFD, a deliberate over-refusal

`seal`, `extract`, every checkout (`--patch-materialize*`, `--snapshot-materialize`, `branch switch`) and the `.prikk`
first-component rule now compare repository paths by the **canonical caseless key**, `NFD(fold(NFD(path)))` with full Unicode case folding (one function in `prikk-object`,
pinned by tests), instead of ASCII case alone. Two paths with one key are one name to a case-insensitive or normalizing file system, so they must not both exist: **`straße` and
`strasse` collide**, as do `É` and `é`, `ẞ` and `ss`, an NFC and an NFD spelling of one name, and `K` and the Kelvin sign. This is stricter than necessary on a case-sensitive file
system, on purpose: a check that protects the disk errs toward refusing, and it **may tighten across Unicode versions**. The refusal names both paths, the non-ASCII characters written
`\u{..}`. A checkout now refuses a colliding state before its first write, naming both paths and writing nothing. `.pri` + U+212A + `k` is refused as the `.prikk` metadata directory.
Branch and tag ref names and maintainer key ids keep ASCII case-folding, unchanged. **`verify` does not ask this rule** (next entry).

### Changed — `verify` judges a sealed block's integrity, and a collision under today's rule is one warning

`verify` re-derives each sealed block's state root **without the collision rule**: a real mismatch still fails, but history that was valid when sealed can never be failed by a
later Unicode version or a crate upgrade that makes two old paths collide (that would read as damage). A sealed tip whose paths collide under this version's rule (a reached block no other
block derives its state from) is instead **one warning per distinct pair** in `verify` and `doctor` (`PRIKK-DOCTOR-SEALED-PATH-COLLISION`; `verify --format json` gains an additive
`sealed_path_collisions` array), exit `0`, naming both paths escaped, saying that `extract`, `checkout` and `branch switch` will refuse to write them, and giving the way out:
`prikk mv <one> <new name>`, then `commit` and `seal`. `seal`, `extract`, every checkout and `branch switch` keep refusing, unchanged. A snapshot manifest still refuses a colliding
state when it is encoded (sealing a checkpoint) and no longer when it is decoded (reading one).

### Changed — a refusal that names an invisible character writes the path with it escaped

`this version of prikk does not accept U+200D (invisible format character) in a repository path: a\u{200d}b.md` (and the reading sentence for history, and `worktree-status`'s refusal text)
now write every non-ASCII character of the path as `\u{..}`; printed raw, a ZWJ is nothing and `a<ZWJ>b.md` read as `ab.md`.

### Changed — a bundle or archive from a format-8 repository is refused by a format-6 or format-7 one, and a bundle's declared format is checked

A bundle or archive declares its **sending repository's** format (a format-8 repository's artifacts declare 8, even with only ASCII paths).
`bundle import`, `bundle preview` and `archive import` now refuse one that declares 8 when the receiving repository is format 6 or 7, before any
object, journal or pointer is written, with a precondition naming both formats, `prikk format upgrade` and that a prikk older than this one cannot open a
format-8 repository; an upgrade followed by the same import succeeds. An artifact from a format-6 or format-7 repository is received by every format.
The bundle's declared format used to be informational, so a bundle could declare anything: `bundle verify`, `bundle preview` and `bundle import` now
refuse a number this build does not know, as `archive verify` always did. **That refusal is no longer worded as damage:** an archive's sentence began
`malformed persisted data:` and now reads `archive declares repository format N, which this build does not know how to read; … so this is not damage` (a
scripted consumer that matched the old prefix must match the new text). Under `--format json`, `bundle import`, `bundle preview` and `archive import` now
print a `refusal-v1` document for both refusals: `"refusal": "repository-format-too-old"` for the receiver older than the artifact, and the existing
`"outside-version-rule"` for an unknown declared number (a different version of prikk wrote it; not damage). Both keep stderr's text and exit `1`.
`bundle preview --format json` prints `refusal-v1` documents (`"command": "bundle-preview"`) for these two ids.
See [Release Compatibility](docs/src/reference/release-compatibility.md#bundle-format-transitions) and [Troubleshooting](docs/src/guide/troubleshooting.md).

### Changed — the top-level help is a grouped summary, and `prikk help [command]` works

`prikk`, `prikk --help` and `prikk -h` now print the commands in groups, in the order of a day's work (start; record your work;
read history and files; branches and tags; share with others; trust; merge; undo sealed work; check and repair), one line each:
the name and a summary. It was 98 lines, up to 622 columns wide, with every full synopsis; it is 63 lines, none longer than
80 columns. **`prikk <command> --help` is unchanged** and carries every synopsis and note. `prikk help <command>` is an exact
alias of it (the same text and exit code), `prikk help` alone is the top-level help, and `prikk help <unknown>` is the
unknown-command error; before, `prikk help` failed with "unknown command: help". The groups and summaries are fields of the one
command table that dispatch uses. A script that read the invocations from the top-level `--help` reads them from each command's own
`--help` now.

### Changed — `verify` and `doctor` count unreached content in one line instead of warning about each Patch and Blob

Almost every `prikk uncommit` leaves a blob (a text `create-file` writes one too), and `received remove` and `doctor --discard-damaged-commits` leave patches and blobs, each of which was a warning
line of its own although nothing was published under it and there is no trust question. They are now **one line**: `unreached content: N object(s) (P patch(es), B blob(s)) that nothing reaches -- …`,
saying what they are (for example, left behind by a commit taken back, a received ref removed, a rolled-back block, discarded commits, or an import refused or interrupted after writing), that they are harmless, that no command removes them yet and that `prikk verify --format json` lists each one; `doctor` gives one `info` issue, `PRIKK-DOCTOR-UNREACHED-CONTENT`.
It is not a warning, and exit codes are unchanged. **A Block or a RefState that nothing reaches keeps its per-object warning** (its publication trust was not checked), `unreached objects: N` stays the
total, and `unreached_objects` in `--format json` is unchanged: every object, each with its type. A script that matched `warning: blob …` or `warning: patch …` in `verify` text, or counted
`PRIKK-DOCTOR-UNREACHED-OBJECT` for a Patch or a Blob, reads the count line (text) or `unreached_objects` (JSON) instead.

### Changed — a lock names its holder, not just a pid; `prikk unlock` says what it knows and why

A lock file recorded only `pid=<n>`, so `prikk unlock` could only ask whether *some* process had that
number, which a reused pid, a reboot, or another container's PID namespace each answer wrongly. A lock
now also records its holder's **start time** and, on Linux, the machine's **boot id** and the holder's
**PID namespace**; `unlock` answers "appears running" only for the same pid with the same start time
(and, on Linux, the same boot, PID namespace and time namespace), on the same machine. The listing prints the reason beside each answer and the
recorded start time, and `doctor`'s held-lock finding prints the same words. What each platform records
is in [Concurrency and locking](docs/src/reference/concurrency-locking.md#what-the-three-liveness-words-mean).

- A lock written by 0.56.0 or earlier lists as **unknown**, "written by an older prikk" — never "does
  not appear to be running", because it records no start time to check.
- A lock body is visible before it is complete (it is created, then written), so the new body starts
  with a version line and ends with an end line; a body cut anywhere lists as **unknown**, "still being
  written, or damaged", and its pid is not used or shown. Before, `pid=12` read from a half-written
  `pid=1234` was checked as process 12.
- A holder that has exited but not been reaped (a zombie) no longer reads as running — but a thread-group
  leader whose main thread has exited while other threads run (state `Z`, `Threads: 2`) is a live process
  and reads as one.
- Three answers that were false of a live holder in the first form of this change are true: a holder in
  **another time namespace** (Linux 5.6+ reports `/proc/<pid>/stat` field 22 with the reader's time-namespace
  offset: 156423 inside a namespace made with `--boottime 1000`, 56423 outside) reads unknown, not "reused";
  a lock taken **on another machine** (a repository on a shared drive) reads unknown, never "the machine
  restarted" or "no such process", because "does not appear to be running" is now said only of a lock known
  to come from this machine (machine identity: `/etc/machine-id`, `gethostuuid`, `MachineGuid`).
- `prikk-ffi` also gains `machine_uuid` (macOS) and `machine_guid` (Windows; `windows-sys` feature
  `Win32_System_Registry`).
- 0.56.0's `unlock` still lists a new lock (it keeps only the `pid=` and `kind=` lines); measured against
  the 0.56.0 binary.
- Internal: `prikk-ffi` gains a macOS process-start-time call and a direct `libc` dependency under
  `cfg(target_os = "macos")` (already in the lockfile through `rustix`); no `unsafe` enters `prikk-store`.

### Changed — `prikk unlock --lock` refuses a holder that appears running unless `--force`

With the holder recorded (above), "appears running" now means the process that took the lock is still the
one running, so it is safe to refuse on. `prikk unlock --lock <path>` on such a lock exits `1` with a
precondition naming the pid and the start time, whether it is given `--yes`, a typed `yes`, or no flag;
`--force` clears it anyway, without asking, at the risk of corrupting what that process is
writing. `--yes` keeps its meaning for a holder that does not appear to be running or is unknown (an older
prikk's lock, a cut body, another namespace or machine). `--yes` and `--force` are no longer synonyms. The help
line and [Concurrency and locking](docs/src/reference/concurrency-locking.md#what-the-three-liveness-words-mean)
define the flags and the three words once.


### Changed — the reference says that no signature, RefUpdate or other record carries a time

`created_at` is `0` at every current signing and ref-update writer, so no block, patch or ref record
carries a time. The sentence is in the data-model reference and the history guide (it was promised for
0.56.0).

### Added — non-ASCII repository paths: `commit` records NFC names in a format-8 repository

A file named `日本語.md` or `café.md` can now be committed, sealed, read back (`tree`, `extract`, `verify`) and exchanged. What a path may contain is decided
by one **explicit table in prikk's source, frozen at format 8** (controls, noncharacters, line and paragraph separators, bidirectional controls and invisible
format characters), not by a Unicode property, so every binary that reads the history agrees. **`commit` records a name only if it is in Unicode
normalization form C (NFC)** and never rewrites a name: a name in another form is refused, naming it and its NFC spelling (written `\u{..}`, because the two
look identical), and an NFC and an NFD spelling of one name side by side are refused naming both. Reading history does not ask for NFC (both spellings are
valid stored history; a documented exception to DC-54's encode/decode symmetry, because the NFC status of a code point unassigned today can change).
**ZWJ (U+200D) and ZWNJ (U+200C) are refused**, with the other invisible format characters, by the owner's ruling: ZWNJ is needed to spell Persian and some
Indic scripts and ZWJ forms many emoji sequences, so a name in those scripts or with such an emoji is refused, and the reason is that both are invisible
(two names that look identical). This is revisited if a consumer asks; admitting them later loosens the table with a format change. `COM¹ COM² COM³ LPT¹ LPT²
LPT³` join the Windows device names. A component is bounded in UTF-8 bytes (255), which already bounds its UTF-16 length; there is no second limit.
A format-6 or format-7 repository still refuses to author a non-ASCII name (naming `prikk format upgrade`), and refuses an **artifact that carries one**:
`bundle import`, `bundle preview`, `archive import` and `sync accept` refuse a patch with a non-ASCII path before writing anything, whatever format the artifact
declares (this closes the corner where a format-7 repository exported what 0.55.0 let in), with `"refusal": "repository-format-too-old"` under `--format json`.
Two crates join the binary, exact versions: `unicode-normalization =0.1.26` (and `tinyvec`, transitive) and `unicase =2.10.0`, both Unicode 18.0.0 (so
`THIRD-PARTY-NOTICES` lists 26 crates); the only `unsafe` is five bounded sites in `unicode-normalization`'s Hangul code, covered by a test of all 11,172
syllables. Their NFC and folding behaviour is pinned by tests, so an upgrade of either cannot change it silently. Comparing paths for collisions with Unicode case
folding is the next entry. See [Path and Worktree Safety](docs/src/reference/path-safety.md).

### Added — `prikk bundle import --adopt` lands a delivered branch as a local branch, and `tag create --target <block id>` is held to the standing `branch create --from` demands

`archive import --adopt` had no twin for a bundle: a branch delivered by `bundle import` was a received ref only, and a block it carried could not be branched from. `bundle import --adopt` closes that,
under the conditions `archive import --adopt` holds, on shared code. A bundle carries RefStates but no RefUpdates, so adoption is by the **receiver's own signature**: every RefState in the delivered
chain must be signed by a MAINTAINER key this repository has adopted (through `verify`'s predicate), the receiver's own maintainer key must be adopted too, the ref must be absent locally, no queued work
may own the name, a non-fast-forward needs `--allow-non-fast-forward`, and (for the current branch) a dirty worktree or a file in the way refuses, all before the first write. It then signs a
`RefUpdate` over each delivered RefState, oldest first, writes **no** `remotes/` pointer for the adopted branch, and materializes the current branch into the worktree. A delivery that cannot be adopted
still lands under `remotes/` as without the flag, with a typeable reason in the text (`not adopted: …`) and in `--format json` (`landed_as`, `adopted`, `remote_reason`, `materialized_*`; additive).
**`tag create --target <block id>` now demands the standing `branch create --from <block id>` demands:** a block only a received ref holds, or that nothing reaches, refuses by name before any write,
naming `bundle import --adopt` and `archive import --adopt` (the received index records no arrival route, so both are named). Before, a tag could be written at such a block without any importer's trust
checks. A block a local branch or tag reaches, and `--target <branch ref>`, are unaffected. `GatedOperation::BundleAdopt` joins the trust-gated list. See
[Commands](docs/src/reference/commands.md) and [Trust and Threat Model](docs/src/reference/trust-threat-model.md).

### Added — `verify` and `doctor` warn once when a format-6 or format-7 repository holds a non-ASCII path

A repository that 0.55.0 let admit a non-ASCII path from an archive reads clean now that format 8 admits non-ASCII paths, but format 7's own rule is that it holds none, and an older prikk would meet
history it cannot read. `verify` prints one `warning:` naming the first path and `prikk format upgrade` (and why: after the upgrade the format makes an older prikk refuse the repository cleanly),
`--format json` gains an additive `non_ascii_paths_in_old_format` array, and `doctor` gives `PRIKK-DOCTOR-NON-ASCII-PATH-IN-OLD-FORMAT` as a warning. Neither fails: both exit `0`.

### Added — every release archive carries `THIRD-PARTY-NOTICES`, and a gate keeps it true

BSD-3-Clause, MIT, Zlib and Unicode-3.0 each ask for their notice in a binary distribution, and the archives shipped `prikk` and
`LICENSE` only. A new file at the repository root, `THIRD-PARTY-NOTICES`, lists every crate linked into the `prikk` binary on any
release target (26 in this release; normal dependencies only, so no proc-macro, build or development crate, and not prikk's own crates) with
its version, SPDX licence expression, the targets that link it, and the full text of each licence file its package ships. It is
generated by `prikk-release-policy notices-generate` and committed. **A fifteenth gate, `notices-check`,** regenerates it and fails
when the committed file differs (a dependency change cannot land without its notices) or when a linked crate ships no licence
file (naming it). It runs in the local gates and in CI's `policy` job. The three tarballs, the Windows zip and both AUR packages
(`/usr/share/licenses/prikk/THIRD-PARTY-NOTICES`) now carry it beside `LICENSE`; the release notes say so. See [Install](docs/src/guide/install.md#licences).

### Added — the installers put `LICENSE` and `THIRD-PARTY-NOTICES` on disk, and the uninstallers remove exactly them

`install.sh` and `install.ps1` used to move only `prikk` out of the archive and delete the rest, so an installer user had neither licence
file. `install.sh` now installs both into `<parent>/share/licenses/prikk` when the install directory is named `bin` and `<parent>/share` already
exists (the default `~/.local/bin` on an ordinary system gives `~/.local/share/licenses/prikk`), and otherwise into
`<install directory>/share/licenses/prikk`, so that `--prefix ~/bin` makes no `~/share`;
`install.ps1` installs them beside `prikk.exe`. `uninstall.sh` and `uninstall.ps1` remove those two files and nothing else, and the
directories the installer made for them, each only when empty: install then uninstall leaves the file system as it was (the install
directory itself, which the installer makes if missing, stays on Unix). An archive from a release before 0.57.0 has neither file: the installer
says so and installs the binary. See [Install](docs/src/guide/install.md#licences).

### Added — `prikk uncommit <patch-id> [--plan-only]` takes back your newest unsealed commit

Promised to inklkunn (2026-10-31, §4: "it acts on a patch named exactly; it has `--plan-only`, and a recovery record so the
discard can be undone"). It is the inverse of `commit` for work that has not been sealed, and nothing is wrong when you run
it: the newest queued patch leaves the queue and is kept in the recovery log, the files in your worktree are not changed (the
next `commit` includes them), and sealed history is never touched (for that, `rollback-draft`).
- **Newest only, healthy queue only.** A patch with others queued after it is refused, naming them; a sealed patch, a block,
  another object and an unknown id are each refused by what they are; a damaged or lost-commit queue refuses with its own row's
  sentence and its own `doctor` verb.
- **The next `commit` authors the same operations.** The plan says, per operation, whether the worktree still holds the change.
  A rename is put back into the rename declarations (so the next `commit` authors a rename again, not a delete and a create
  with a new identity); a rename declared since that overlaps refuses before anything is written.
- **A re-run finishes an interrupted run** and says so (naming the earlier run when the recovery log holds it; the same state is also what a lost acknowledged commit looks like, and then the sentence says both). Between the WAL cut and the witness rewrite, `verify` and `doctor` read
  the queue as a lost commit and now add that running `prikk uncommit` again finishes it.
- **After the only queued patch leaves, the session is an empty queue**, the state `seal` leaves, and the worktree's record
  matches it.
- **The undo** is `prikk doctor --recovery-restore <run>` (the run id is printed). It now also restores the worktree's record
  and the rename declarations, and refuses once anything has changed since. Each recovery entry is saved just before the write
  it undoes. Each run records its kind in its entries, and the restore's closing sentence follows it (after an `uncommit` it
  says the commit is queued again, not that damage is back).
- Text only, with the exit codes of the other repairs (0 done, 1 refused, 2 usage); no `--format json` until the CLI's JSON
  tier is decided (0.59.0). Raced against a `commit` loop (300 rounds): each ended in one of its two allowed states and `verify`
  read clean every time. See [Commands](docs/src/reference/commands.md) and [Worktree patch
  authoring](docs/src/guide/patches/worktree-patch.md).

### Added — `cat --output` applies the recorded mode, and `cat --format json` refusals are `refusal-v1`

Promised in stikk letter 029 (§4.5). `prikk cat --path <p> --output <file>` now writes the file with the mode
prikk recorded (0755 stays executable, anything else is 0644), also over an existing file with `--force`,
through the one function `extract` uses; only those two modes are ever applied, and a setuid, setgid or
sticky bit is never taken from content. Where there is no POSIX mode (Windows) nothing is applied, as in
`extract`. Under `--format json`, every refusal `cat` exits `1` for now prints one `refusal-v1` document to
stdout with `"command": "cat"`, and stderr and the exit code are unchanged. Eight of its nine ids are
`extract`'s, with the same meaning; the new one is `path-not-found`. See [Tree and
cat](docs/src/guide/tree-and-cat.md).

### Added — `verify --format json` carries the block seals, item counts, failed objects and unverifiable signatures

Promised in stikk letter 029 (1.2) and inklkunn's 2026-10-31 letter (§1: "the same field reaches
`verify-report-v1`"). `verify-report-v1` gains, additively within the version (a consumer written against
the older field set reads these documents unchanged), what `verify`'s text has always printed:
- **`block_seals`**: every reached Block's `sealed_by` (the key ids it records, **as recorded, not as
  trusted**: the same field and function as `log`'s, so it reads the same before and after `trust maintainer
  remove`), `trusted_by`, and each signature's outcome beside it. stikk's case: `colleague` sealed 1 of 3,
  before the key is removed and after.
- **`object_items`**, **`failed_objects`** (typed: object type, id when known, locator, class `corrupt` or
  `outside-version-rule`), **`unverifiable_author_signatures`**.
- **`publication_trust_issues`**, typed: `code`, `object_type`, `object_id`, `key_id`, `outcome`.
`log` and `verify` list the **Block's** signatures; `bundle preview` lists the delivered tip RefState's, and
the two can differ. `ways_out` is not here (the JSON tier round, 0.59.0). No extra verification work: the
per-signature outcomes come from the single pass that already decided each block's trust.
See [Commands](docs/src/reference/commands.md).

### Added — `log --format json` carries `parent_block_ids` and `sealed_by`

Promised in stikk letter 029 (§4.3) and inklkunn's 2026-10-31 letter (§1). Each block in `log-report-v1`
gains two fields, additive within the version (a consumer written against the older field set reads these
documents unchanged; `parent_count` is kept):
- **`parent_block_ids`**: the Block's own parents as stored, sorted by object id (the order carries no
  "first parent"; a root block has `[]`).
- **`sealed_by`**: the MAINTAINER key ids the Block's seal records, **as recorded, not as trusted**: it
  reads the same before and after `trust maintainer remove` of a sealer, and lists a sealer this
  repository never adopted. The same function builds `bundle preview`'s `sealed_by`.
See [History inspection](docs/src/guide/history.md).

### Added — `prikk branch create heads/<name> --from <block id>`

Promised in stikk letter 029 (1.1). `--from` now takes a bare block id (64 lowercase hex characters) as well
as a ref, for a block that **a local branch or tag reaches**. Going back to an earlier block no longer
takes a tag you did not ask for. The id is resolved by the point resolver `cat`, `tree` and `extract` use
(an id the store does not hold, or of another kind, refuses saying what it is); the RefState written is the
one a ref route writes. A block held **only through a received ref**, or **reached by no ref**, refuses by
name before anything is written, with the received ref(s) that hold it and the way forward
(`prikk archive import <archive> --adopt` or `prikk bundle import --input <bundle> --adopt`, then the same command): a branch published there would bypass
the trust checks `--adopt` makes. See
[Commands](docs/src/reference/commands.md).

### Added — `prikk doctor --rebuild-caches [--plan-only]`, and git's racy-entry rule for the commit-index

`verify` and `doctor` now name one command for a divergence of either derived cache: **`prikk doctor
--rebuild-caches`** rebuilds every derived cache that has a divergence check, under the active lock `commit`
takes (a `commit` running meanwhile fails with `lock conflict` instead of racing it), names each cache and the
count it read, and `--plan-only` counts what it would read and writes nothing. The caches hold no history: no
recovery-log entry.
- the **commit-index** is rebuilt from the worktree: every file `commit` would scan is read once (the current
  branch's baseline decides each file's kind). This is the way out for the case `commit` cannot see on its own,
  an entry that hides a same-size rewrite whose mtime a tool put back;
- the **lifecycle-state cache** is rebuilt by a full replay of the current branch's lineage from scratch (never an
  incremental step). `verify` and `doctor` say "before your next commit" for it, because `commit` trusts it for an
  incremental step and a divergent one can make the next commits wrong until a full replay replaces it (every 64
  steps otherwise). `doctor` stays a warning.

`commit` no longer records an entry for a file whose mtime is not older than the file system's own
clock when `commit` took its lock (git's racy-entry rule), so a rewrite inside one timestamp tick can no
longer hide behind a recorded stat: on a coarse-clock file system (an older kernel's tick, NTFS, FAT's 2
seconds) `commit` silently skipped such a change; it reads the file instead, once.

## 0.56.0 — 2026-11-08

### Security

- **A forged MAINTAINER signature on a Block or RefState, on the tip or on an ancestor, was
  admitted by `bundle import` and `archive import`** (see "Fixed — `bundle import` and `archive
  import` admitted a Block or RefState whose MAINTAINER signature does not verify"). Affected:
  0.53.0, 0.54.1 and 0.55.0 (measured), and every earlier release that has `bundle import` or
  `archive import` (from reading the code; not run). To check a repository, run `prikk verify`: an admitted forgery is
  reported as `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`, and the exit code is `1`. To remove it,
  run `prikk received remove remotes/<ref>` (add `--plan-only` first to see what it would remove);
  `verify` then exits `0`. The objects stay and are reported as `unreached objects` warnings; no
  command removes them.
- **A rollback, a divergent rewrite or an unrelated history silently replaced a received pointer
  in `bundle import` and `archive import`** (see "Fixed — a rollback, a divergent rewrite or an
  unrelated history silently replaced a received pointer"). Affected: 0.53.0, 0.54.1 and 0.55.0
  (measured), and every earlier release that has `bundle import` or `archive import` (from
  reading the code; not run). Nothing marks a pointer that was already replaced: compare `prikk log --ref remotes/<name>` (or
  `prikk branch list --all`) with the tip you expect. Import the right delivery again: one that
  extends the pointer is accepted, and one that diverges from it needs `--allow-non-fast-forward`,
  which you should pass only when you mean it.
- **`archive import` admitted a patch whose path is not ASCII, and `archive verify` called such an
  archive sound** (see "Fixed — `archive import` admitted a patch whose path this version does not
  accept"). Affected: 0.55.0 (measured), and every earlier release that has `archive import` (from
  reading the code; not run). In a repository that admitted one, `verify` and `doctor` fail
  (`PRIKK-DOCTOR-VERIFY-BLOCK-STATE-OUTSIDE-VERSION-RULE`, exit `1`), under 0.55.0 as well.
  `prikk received remove remotes/<ref>` takes the pointer away, but `verify` keeps failing and no
  command deletes the block. To keep your own history, carry it to a new repository under the
  same user account, so that it holds the same keys: run `prikk setup <new-dir>`, then for each
  branch run `prikk sync have heads/<branch> --output have.bin` in the new repository, `prikk sync
  build heads/<branch> --have have.bin --output art.bin` in the old one, and `prikk sync accept
  art.bin --claims-out claims.txt` followed by `prikk sync seal heads/<branch> --claims
  claims.txt` in the new one. Block ids, messages and files stay the same, and `verify` exits `0`
  there. Received refs and trust entries other than your own key are not carried. Before carrying
  a second branch, create it in the new repository with `prikk branch create heads/<other> --from
  heads/<branch>`.
- **`extract --claim` extracted a claim whose MAINTAINER signature is forged or missing** (see
  "Fixed — `extract --claim` extracted a forged or unsigned claim, and anchored on a parent no
  branch reaches"). Affected: 0.55.0 (measured), and every earlier release that has `extract
  --claim` (0.54.0 and 0.54.1; from reading the code, not run). It needs a repository that has
  adopted the signer's key id: a claim by a signer it has not adopted still extracts. Run `prikk
  extract --claim <claim-id> <new-dir>` again for any claim from a source you do not control: a
  forged claim is refused (`claim-signature-invalid`, exit `1`, nothing written) and a sound one
  writes the same files. 0.55.0 left nothing in `.prikk`; the output directory it wrote is the only
  trace.

### Upgrading

- **`bundle import` and `archive import` refuse a delivery that is a rollback, a divergent rewrite
  or an unrelated history** against the received pointer they would replace; 0.55.0 replaced the
  pointer without a word. Pass `--allow-non-fast-forward` when that is what you mean, for example
  to restore an older backup over a newer copy. A delivery that is the same tip or a plain
  extension, or that finds no pointer to replace, is not affected.
- **`bundle import` and `archive import` refuse a MAINTAINER signature that names an adopted key
  id but does not verify against that key.** Two installations that both still use the legacy key
  id `maintainer` (every installation made before 0.45.0) can no longer exchange history: the
  sending maintainer signs under a distinct id (`prikk key generate --out <path>`, or
  `PRIKK_MAINTAINER_KEY_ID`), and the receiving repository adopts that id with `prikk trust
  maintainer add`.
- **`merge --into`, `branch create --from`, `sync seal` and `archive import --adopt` write the
  worktree when they move the current branch, and refuse before writing anything** if the worktree
  has uncommitted changes (commit or restore them) or an untracked file sits where the new files
  go (move it aside). Run them from a clean worktree.
- **`commit` refuses to author over a path the worktree was never brought up to date for,** and
  names the command that does it, `prikk branch switch <branch>`. Run that command, then commit
  again.
- **`extract --claim` refuses a claim whose MAINTAINER signature is forged or missing,** where
  0.55.0 extracted it. A claim signed by a key this repository has not adopted still extracts.
- **`archive import` and `archive verify` refuse an archive whose patches name a non-ASCII path,**
  as `outside-version-rule`; 0.55.0 admitted it and called it sound.
- **`sync pending` lists fewer patches:** only a patch some held recognition claim names and no
  held block seals. A script that used it to find every patch without a sealing block should read
  `show --format json`'s `state` instead.
- **`log --ref` exits `1`, not `0`,** for a block id and for a value that is neither a ref name nor
  a block id.
- **`verify` and `doctor` may now report `unreached objects: N` on a repository that 0.55.0
  reported as clean:** patch and blob objects nothing reaches (after a rollback, a `received
  remove`, or an interrupted import) are counted too. The count is a non-blocking warning; the exit
  code does not change.
- **No migration is needed.** `.prikk/worktree.baseline` is new (`init` and `setup` write it); a
  repository made by an earlier release gets it at its first `commit`, `seal`, or switch to
  another branch,
  and works without it until then. An `archive import` that 0.55.0 left unfinished resumes under
  0.56.0.
- **`uninstall.sh` accepts `--prefix <dir>` and refuses any other argument;** `uninstall.ps1`
  refuses any argument at all. A wrapper that passed other arguments to either must stop.
- **If you call the `prikk-store` library (this changes its public API):**
  - `execute_merge` takes a trailing `current_branch: Option<&str>`; pass `None` for 0.55.0's
    behaviour (the worktree is never written).
  - `ArchiveImportOptions` is no longer `Copy`; call `.clone()`.
  - `BlockStateStatus::Failed`, `ObjectItemStatus::Failed` (new `kind`) and
    `ShowPathResolution::Unresolved` (new `reason`) gained a field, and `BundleImportOptions`,
    `BundlePreviewReport` and `MergeExecutionReport` gained fields. All of them are now
    `#[non_exhaustive]`, so later fields will not break you again: match the variants with `..`,
    build `BundleImportOptions` with `default_limits()` and its `with_*` methods
    (`with_allow_non_fast_forward` is new), and read the reports field by field.
  - New public enums and structs (for example `PatchState`, `BundleConnectivityClass`,
    `DecodeFailureKind`) are `#[non_exhaustive]` from the start: match them with a wildcard arm,
    as you already must for `PrikkError`, which gained four variants.
- **`bundle import` and `archive import` check every maintainer signature before they write
  anything, and that takes time:** about 0.55–0.6 s for 20,000 signed objects (a history of about
  10,000 steps), growing in step with the number of signatures. That is about 22 % of an
  `archive import` and about 5 % of a `bundle import` of that size, and a `bundle import` needs
  about 9 MiB more memory (release build, in-memory filesystem; a disk adds its own time to the
  rest of the import).
- **`archive import --adopt` looks for files in the way before it writes anything,** which costs
  about 34 ms at 10,000 files and 70 ms at 20,000, about 9 % of the import, and about 2–3 MiB more
  memory (same build and filesystem).
- **`commit` on a large tree needs about 10 % more memory:** about 11 MiB more at 64,000 files
  (release build). It keeps a second per-path record of what the worktree was last written from,
  which is what lets it refuse to author over a path the worktree never received.

### Output changes

Commands that print a machine-readable `refusal-v1` document under `--format json` write it to
stdout, with the same text on stderr and the same exit code (`1`) as without the flag.

**`log`**
- **`log --ref <block id naming nothing here>`:** before, exit `0` and `history: <empty>`
  (`"blocks": []` under `--format json`); after, exit `1` and `error: precondition not met: block
  <id> is not in this repository`.
- **`log --ref <a block id this repository holds>`:** before, the same empty answer; after, exit
  `1` and ``error: <id> is a block id; `log` does not show history ending at a block -- a block
  can have more than one parent, so there is no single next entry to walk; expected a ref name
  (heads/…, tags/… or remotes/…)``.
- **`log --ref <neither a ref name nor a block id>`:** before, exit `0` and an empty history;
  after, exit `1` and `error: invalid name: <value> is not a point this command reads: expected a
  ref name (heads/…, tags/… or remotes/…) or a block id (64 lowercase hex characters)`.

**Locks**
- **Any command that meets a held lock:** the `lock conflict` error gains a closing clause. Before,
  `error: lock conflict: <kind> lock already exists: <path>`; after, the same text followed by `` --
  run `prikk unlock` to list held locks, or `prikk unlock --lock <path>` to clear one once the
  process that held it is confirmed gone``. Exit code unchanged.
- **`doctor`:** one new informational diagnostic per held lock (`active.lock`, a ref lock or a
  container lock), `info [PRIKK-DOCTOR-HELD-LOCK]: a <kind> lock is held: <path> (recorded pid:
  <n>, liveness: <advisory>)`. Before, a crash during `bundle import`, which writes no journal,
  left `doctor` silent about its lock. `doctor`'s exit code is unchanged.
- **Any command whose exclusive create of a file fails for a reason other than "already exists"**
  (a lock file, a marker, a key index): the `i/o error` now begins with the file's path. Before,
  `error: i/o error: Access is denied. (os error 5)`; after, `error: i/o error: <kind> lock:
  <path>: Access is denied. (os error 5)` (for a lock; other files print their path first).

**A path outside this version's rule (today: non-ASCII)**
- **`verify`, `doctor`, `show`, `tree`, `extract`, `commit` replaying history, `bundle
  import`/`verify`/`preview`, `archive import`/`verify`:** before, the message called the path
  "malformed" or "does not decode" and could end with "non-ASCII paths are deferred until Unicode
  NFC normalization is implemented"; after, `invalid name: <path> is outside what this version of
  prikk accepts, and a newer version of prikk may have written it`. All of them still refuse,
  except that `archive import` and `archive verify` used to accept an archive carrying such a path
  (see "Fixed — `archive import` admitted a patch whose path this version does not accept").
- **A worktree file with such a name, met by `commit`, `diff` or `status`:** `this version of prikk
  does not accept non-ASCII repository paths: <path>`, naming the file.
- **`doctor`:** such a path is reported as `PRIKK-DOCTOR-VERIFY-OBJECT-OUTSIDE-VERSION-RULE` or
  `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-OUTSIDE-VERSION-RULE` (severity `error`) with the recommendation
  `no repair is needed: this path is outside what this version of prikk accepts, and a newer
  version of prikk may have written it; read it with a newer version of prikk`. Before, it was
  `PRIKK-DOCTOR-VERIFY-OBJECT-INCOMPLETE` or `-BLOCK-STATE-INCOMPLETE` with `preserve the
  repository and inspect the failing object before attempting repair`.
- **`bundle import`, `archive import` and `extract --ref`/`--claim`, under `--format json`:** a
  `refusal-v1` document with `"refusal": "outside-version-rule"` (`"command"`: `bundle-import`,
  `archive-import` or `extract`). Before, the two importers printed nothing on stdout for this
  cause, and `extract` said `damaged-repository`; an empty, absolute, too-long or otherwise
  ill-formed path still reads `damaged-repository`.

**`bundle import`, `bundle preview`**
- **`bundle import` of a rollback, a divergent rewrite or an unrelated history,** against an
  existing received pointer: before, exit `0` and the pointer replaced; after, exit `1`, ``error:
  precondition not met: bundle import: this delivery classifies as
  `<rollback|diverged|does-not-connect>` against <ref>'s current pointer -- refusing rather than
  silently rewriting received history; pass --allow-non-fast-forward to accept a delivery that
  does not simply extend the pointer it would replace``, and nothing written.
  `--allow-non-fast-forward` is new. Under `--format json` the
  refusal is `refusal-v1` with `"command": "bundle-import"`, `"reason": null` and `"refusal"` one
  of `rollback`, `diverged`, `does-not-connect`.
- **`bundle import` text:** gains a `class:` line (`no-local-history`, `already-at-tip`,
  `fast-forward`, `rollback`, `diverged` or `does-not-connect`) and, when the delivery's own
  publication history can be compared, `ref state chain: <extends|older|unrelated>`. A delivery
  that is `already-at-tip` but whose publication history is `older` writes every object it carries,
  leaves the received pointer unchanged, exits `0`, and says so (`note: every object was written,
  but the pointer at <ref> was left unchanged -- …`).
- **`bundle import --format json`:** new. Prints `bundle-import-report-v1`; see Added.
- **`bundle import` of a Block or RefState with a forged signature:** before, imported, and only a
  later `verify` failed; after, exit `1`, `error: precondition not met: <object> <id> carries a
  MAINTAINER signature by adopted key <key id> that does not verify: … -- a forgery, or another
  maintainer using the same key id; if it is the latter, that maintainer should sign under a
  distinct id next time … and you adopt it under that id with `prikk trust maintainer add --key-id
  <that id> --public-key <its public key>`; refusing before admitting it`. Under `--format json`,
  `refusal-v1` with `"refusal": "forged-publication-signature"`. A signature naming a key this
  repository has never adopted is not refused.
- **`bundle preview --format json`:** adds `class`, `ref_state_chain`, `import_class`,
  `import_ref_state_chain` and `sealed_by_signatures`; `connectivity` keeps its five values
  (`already-at-tip` and `rollback` both still read `already-included`). The text form prints
  `class:`, `bundle import of this delivery would classify as: <class>` with an indented `ref
  state chain:` line, and each sealer's outcome (`<key id>: sound (reported, not trusted)`).
- **`bundle preview --ref remotes/<name>`:** before, always `no-local-history`, whatever had been
  received; after, the answer against the pointer received under that exact name, or a refusal
  naming the missing ref if none was.

**`archive import`, `archive verify`**
- **`archive import` of a rollback, divergent or unrelated landing** (the default, and
  `--adopt`'s fall-through to `remotes/…`), and **`archive import --adopt`** over the received
  pointer already held at the name it would otherwise land under: before, exit `0`; after, the same
  refusal as `bundle import` (exit `1`), before anything is written, unless
  `--allow-non-fast-forward` is given. Under `--format json`, `refusal-v1` with `"command":
  "archive-import"` and the same ids. The forged-signature and outside-version-rule refusals above
  apply to it too.
- **`archive import` text:** each landing gains `class:` and `ref state chain:` lines; `adopted as
  a local branch` gains a parenthesis when the class let it through (`(<reason>)`) or when an
  earlier, interrupted run completed it (`(completed by an earlier, interrupted run of this
  import)`).
- **`archive import --format json`:** each entry of `landings` gains `class`, `ref_state_chain`
  and `completed_by_interrupted_run`, for every landing, not only a refused one; the document gains `materialized_into_worktree`,
  `materialized_written_files`, `materialized_unchanged_files` and `materialized_deleted_files`.
- **`archive import` and `archive verify` of an archive carrying a patch whose operations do not
  decode:** before, `archive import` landed it and `archive verify` reported the archive
  consistent; after, both refuse, as `bundle import` already did.
- **`archive verify` (text and `--format json`'s `"status"` per carried maintainer key):** before,
  always `carried, not adopted`; after, one of `adopted`, `carried, not adopted`, `carried,
  conflicts with an adopted key`, `carried, not checked against a repository`. A `.prikk` that is
  present but unreadable also prints one line to stderr, `a repository is here, but it could not
  be read (<reason>); carried keys were not checked against it`. The exit code is unchanged.

**`extract`**
- **`extract --claim`:** refuses a forged or unsigned claim at any link of its chain (before, exit
  `0`), and a claim whose declared parent is held but reachable from no branch or received history
  (before, accepted as an anchor). `refusal-v1` ids for `extract` go from fifteen to twenty: new
  `claim-signature-invalid`, `claim-does-not-fold`, `claim-chain-shared-block`,
  `claim-chain-cycle`, plus `outside-version-rule` (above); `claim-parent-not-sealed` now also covers
  a parent that is held but unreachable.
- **`extract --format json`:** `extract-report-v1` adds `chain` (every link, oldest claim first,
  each with `claim_id`, `target_block_id`, `parent_block_ids`, `signature` and
  `other_candidates`) and `chain_signature` (the weakest outcome across the chain, `null` for a
  ref or block id); `claim_parent_block_id` keeps its meaning. The text form prints `chain: <n>
  link(s), root to foot`, one `link N: claim <id> (<outcome>)` line per link, and an `unverified`
  line when any link's signer is not adopted.

**`show`, `sync pending`, `verify`**
- **`show --format json`:** every patch gains `state` (`queued`, `pending`, `sealed` or `unclaimed`)
  and `resolved_through_claim_id`; an unresolved `unresolved_node_id` gains `reason`. The text form
  prints `resolved through claim: <id>` and `<unresolved node <id>: <reason>>`. A patch whose
  block is held but no ref reaches (after a rollback or a `received remove`) now reads `sealed`;
  before, it read as unsealed.
- **`sync pending`:** membership narrowed (see Upgrading); the text form (a count line and one id
  per line) keeps its exact shape. **`sync pending --format json`:** before, `error: unknown sync
  pending argument: --format` (exit `2`); after, `sync-pending-v1`.
- **`verify --format json` and `doctor`:** `unreached_objects[].object_type` and
  `PRIKK-DOCTOR-UNREACHED-OBJECT` also cover `patch` and `blob`; `verify`'s `unreached objects: N`
  counts them. Exit codes are unchanged.

**The worktree and the current branch**
- **`commit`:** a path that is stale against the worktree's record now refuses, exit `1`: ``error:
  precondition not met: refusing to commit: <ref> is now at <state>, and this worktree was last
  written from <state>; …; run `prikk branch switch <ref>` to bring the worktree up to date, then
  commit again``. Before, it authored the path as a deletion or an ordinary edit (measured on
  0.55.0: after a `merge --into` of the current branch that brought in `c.txt`, `commit` recorded
  `delete-file c.txt`).
- **`worktree-status`:** when the worktree has fallen behind its ref, the text form prints one
  `worktree: behind <ref> (<n> file(s) it added since this worktree was last written from it are
  not here yet; not a deletion); run `prikk branch switch <current branch>` …` line instead of a
  `missing` line per file; `--format json` adds `behind_ref` (`null` when current) and leaves
  `changes` as it was.
- **`merge --into <current branch>`, `branch create --from <ref>` (unborn current branch), `sync
  seal` (current branch), `archive import --adopt` (current branch):** each prints `materialized
  into the worktree: files written: <n>, unchanged: <n>, deleted: <n>`, and refuses, before writing,
  with ``error: precondition not met: the worktree is not clean against <ref>: <path> (modified);
  commit it, or restore those files, before <action> (`prikk worktree-status` lists them)`` or
  ``error: precondition not met: <n> file(s) are in the way of <ref>'s files: <path> (<why>); move
  them aside before <action> (nothing was written)``. Before, they left the worktree as it was.
- **`merge --into`, `branch create --from`, `archive import --adopt`:** refuse to move a ref the
  active WAL holds queued work for: ``error: precondition not met: the active WAL holds unsealed
  work for <ref>; seal it (`prikk seal --allow-no-audit --ref <ref>`) before <action>``. Before,
  they moved it.
- **`branch switch <the current branch>`:** before, always a no-op; after, it brings the worktree up
  to date when the worktree's record shows it behind the branch (and prints the usual `files
  written` counts), and is a no-op otherwise.
- **`rollback-draft --append-inverse`:** prints a closing `note: the worktree is unchanged by this
  draft; run `prikk seal`, then `prikk branch switch <ref>`, to apply the inverse`.

**Trust**
- **`trust maintainer add --key-id <removed id> --public-key <a different key>`:** before, `error:
  precondition not met: maintainer key id <id> is already adopted with a different public key …`,
  which was false for a removed id; after, ``… maintainer key id <id> is not currently adopted (it
  was removed), but it stays bound to the public key it was first adopted with, and a different
  public key is refused …``, naming the same way forward. The message for an adopted id, exit `1`
  and the `precondition not met:` prefix are unchanged.
- **`trust maintainer add --format json`:** before, `error: unknown trust maintainer add argument:
  --format` (exit `2`); after, `trust-add-v1` on success, and `refusal-v1` with `"command":
  "trust-maintainer-add"` and `"refusal"` `maintainer-key-id-adopted-with-different-key` or
  `maintainer-key-id-bound-to-removed-key` for the refusal above. Any other failure prints no
  document.

**Installers**
- **`uninstall.sh`:** accepts `--prefix <dir>`; ``prikk-uninstall: unrecognized argument: <arg>``,
  `prikk-uninstall: --prefix needs a directory` (a missing or empty value) and `prikk-uninstall:
  --prefix <dir> and $PRIKK_INSTALL_DIR=<dir> disagree; pass only one`, each exit `1` with nothing
  removed. Before, it read no arguments at all and removed the binary at the default location.
  **`uninstall.ps1`:** throws `prikk-uninstall: this script accepts no arguments (got '<arg>'); it
  reads $env:PRIKK_INSTALL_DIR only` for any argument.

### Fixed — a commit after a merge, an import or a seal recorded files the worktree never received as deleted

`merge --into`, `branch create --from`, `sync seal` and `archive import --adopt` moved the current
branch without writing the worktree, so the next `commit` read the gap as the user's own change: a
file the branch had gained was authored as a deletion, and a file whose content, mode or node the
command had changed was authored as an ordinary edit that silently reverted it. Measured on 0.55.0:
after a `merge --into` of the current branch that brought in `c.txt`, `commit` recorded
`delete-file c.txt`. The worktree now follows the current branch:

- **`commit` remembers, per path, what the worktree was last written from,** and refuses before
  authoring anything for a path whose live and recorded states disagree in content, mode, kind,
  presence or node — whichever ref the record names, and whichever ref is being committed onto —
  naming every such path and the command that catches the worktree up. Every command the refusal
  names, run as written, is followed by the same `commit` going through. When the commit is onto
  the current branch, that is `prikk branch switch <the record's own ref>`, and also `prikk branch
  switch <the current branch>` when that branch is published; when it is `commit --ref <x>` onto
  any other ref, it is `prikk branch switch <x>` alone, substituted literally. A path that is not
  stale, or one the worktree already matches, is authored as before. A refused `commit` leaves
  `.prikk` unchanged except for its cache, as `worktree-status` itself does. The record the guard
  reads is worktree-local and derived: one that is absent, empty, unreadable or names a Block the
  repository does not hold is ignored and rewritten by the next `commit`, `seal` or switch.
- **The four commands above bring a clean worktree along or refuse before they write anything.**
  Each requires the worktree to be clean against its record and no untracked file to sit where the
  new files go; each then marks the worktree, publishes as before, writes the new tip's files
  through the path `branch switch` uses, and records the new baseline. A refused command writes no
  object (`verify` reports no unreached object afterward) and leaves `.prikk` unchanged except for
  its cache; moving the file aside and running it again is all a caller needs to do. If a file
  appears in the way after the publish (created by another program), the error says the branch was
  published and that `branch switch <the current branch>` finishes the write.
  - `merge --into` judges the files in the way against the state the merge Block will commit.
  - `sync seal` treats a single `--claim` as a batch of one, checks once before the first claim
    seals, and writes the worktree once after the last. Sealing in order and stopping at the first
    failure, with no rollback, is unchanged: when a later claim fails after an earlier one has
    published, the earlier seal stays, the tip it produced is still written into the worktree, and
    the batch's error follows. A batch that seals nothing writes nothing and prints no
    `materialized` line.
  - `archive import --adopt` runs both checks before the import journal exists, so a refusal has
    admitted nothing from the archive; the early check reads the archive's own patch and blob
    sections in place. The clean check and a second in-the-way check run again immediately before
    the publish, on a fresh import and a resumed one alike, for a file created by another program
    in between; that refusal says the archive's objects are already admitted and the journal
    written, and that running the same import again resumes it. Resuming an import that crashed
    between a landing's publish and its write into the worktree reports the landing as adopted,
    completed by the earlier run, writes no `remotes/` pointer for it, and finishes the write
    itself. That report needs a genuine resume of this import's own journal and a ref that was
    absent when its plan was computed: a ref some other, earlier import already adopted at the same
    tip reports the ordinary `remotes/` fall-through, as an uninterrupted run would. A journal
    written by an older binary resumes with that ordinary fall-through.
- **`branch switch <the current branch>` resyncs a worktree that has fallen behind,** judging
  "clean", and which files the old baseline held, against the worktree's record whichever ref it
  names (a `commit --ref <other>` used to leave the record and the current-branch pointer naming
  different refs, so neither a self-switch nor a switch to the record's ref could resync). It also
  resyncs when the current branch has never been published and the record reads behind it,
  materializing its empty state — the shape `commit --ref heads/topic` then `seal` leaves; before,
  that switch refused with "does not exist; run `prikk branch create …` first". A queued, unsealed
  fold that moved (as `rollback-draft --append-inverse` moves it) is detected the same way but is
  never written into the worktree directly by a bare self-switch: that would bypass the verified
  replay every other switch uses, so it refuses and names `seal` then `branch switch <the current
  branch>`; `seal` advances the worktree's record only when the worktree already matched the fold
  it sealed, so that second switch resyncs.
- **`worktree-status` says `behind <ref>`** when the record shows the worktree behind that ref's
  sealed tip, its queued fold, or both, instead of calling every file the ref gained `missing`; a
  file the user really deleted still reads `missing`.
- **`merge --into`, `branch create --from` and `archive import --adopt` refuse to move a ref the
  active WAL holds queued work for,** before any write; they used to move it out from under the
  queue, leaving the queued patch authored against a tip that was no longer current. `sync seal`
  and `rollback-draft --append-inverse` already refused on any non-empty queue.

### Fixed — a rollback, a divergent rewrite or an unrelated history silently replaced a received pointer

`bundle import` and `archive import` overwrote the received pointer with any delivery that decoded
and was admitted, including one that moved it backward or onto an unrelated history. Both now
classify the delivery against the pointer it would replace — `no-local-history`, `already-at-tip`,
`fast-forward`, `rollback`, `diverged` or `does-not-connect` — and refuse the last three when a
pointer exists, before anything is written, unless `--allow-non-fast-forward` is given (the refusal
names the class; the ids are under Output changes). An `archive import` landing is classified
against the received pointer of the same name before any object is written, so a refusal leaves
the repository exactly as found, with no unfinished import record; `archive import --adopt` also
classifies against the received pointer already held at the name a ref would otherwise land under,
and the note saying why a ref landed under `remotes/` names the class when the flag let it through.
Resuming an interrupted import works as before and still catches the pointer moving again in the
gap. A delivery that is `already-at-tip` but whose own publication history is older writes every
object it carries and leaves the pointer alone.

### Fixed — `bundle import` and `archive import` admitted a Block or RefState whose MAINTAINER signature does not verify

Neither importer checked publication trust at admission; only a later `prikk verify` caught a
signature that named an adopted key id but did not verify against that key, by which time the
object was durably admitted (`archive import --adopt` landed it under `remotes/`, marked not
adopted, never as a local branch). Both now check every Block and RefState the delivery would admit, not only its tip, each
once, and refuse before the first write. The same check `verify` and `seal` apply
(`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`) decides it; a signature by a key this repository has
never adopted (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`) is not refused and imports as before. The
refusal names both possible causes, a forgery or another maintainer using the same key id, and the
route for the second: the sending maintainer signs under a distinct id, and the receiver adopts it
with `prikk trust maintainer add` (the same route `trust maintainer add`'s own collision refusal
names). The message and ids are under Output changes.

### Fixed — `extract --claim` extracted a forged or unsigned claim, and anchored on a parent no branch reaches

`extract --claim` checked no signature. It now checks every claim of its chain: a signature that
names an adopted key but does not verify, or no MAINTAINER signature at all, refuses; a signature
naming a key that is simply not adopted still extracts, as before. A claim whose declared parent is
held but reachable from no branch or received history (one orphaned by a later `received remove`,
say) was accepted as an anchor; it now refuses the way a parent never received does. A claim whose
patches do not apply onto the state before it reads as that specifically rather than as
repository damage.

### Fixed — `archive import` admitted a patch whose path this version does not accept

`archive import` stored the patches an archive carries without decoding their operations, so a
patch naming a non-ASCII path was admitted, and `archive verify` called such an archive
structurally sound. `verify` and `doctor` then failed on the stored block
(`PRIKK-DOCTOR-VERIFY-BLOCK-STATE-OUTSIDE-VERSION-RULE`). Both now read the carried patches' paths
before the first write and refuse the archive (`invalid name: <path> is outside what this version
of prikk accepts, and a newer version of prikk may have written it`; `"refusal":
"outside-version-rule"` under `--format json`), and `.prikk` is left byte for byte as it was.

### Fixed

- **On Windows, two writers racing for one lock could fail with `Access is denied` instead of a
  lock conflict.** A lock file one writer had just released could not be opened while its removal
  was still pending, and Windows answers that with "access denied" rather than "already exists".
  A denied create of a lock file is now retried for a short time (about 100 ms at most): a writer
  either gets the lock or gets `lock conflict`, and nothing had been written when it failed. If the
  denial persists and the lock file is there, it is reported as the lock conflict it is; if it
  persists with no lock file, it is a real permission problem and is reported as itself, now naming
  the file. Seen once in CI (one run in about 500 since the test was added).
- **`uninstall.sh --prefix <dir>` ignored `--prefix` and removed the binary at the default
  location instead** (found by an external consumer): `uninstall.sh` read only `$PRIKK_INSTALL_DIR`
  and never its own arguments. It now accepts `--prefix`, refuses an argument it does not
  recognize, refuses a `--prefix` and `$PRIKK_INSTALL_DIR` that disagree (naming both), and refuses
  a missing or empty `--prefix` value before removing anything (`--prefix ""` used to target
  `/prikk` and still print "done"; a missing value aborted with a raw shell error). `uninstall.ps1`
  has no `--prefix` to disagree with (like `install.ps1` it is environment-only, since the one-line
  `irm | iex` form cannot forward arguments), so it refuses any argument.
- **`trust maintainer add` told a falsehood for a removed key id.** After `trust maintainer remove
  --key-id x`, adding `x` with a different public key refused with "already adopted with a different
  public key", although `x` is not adopted. The refusal itself is right and unchanged: a key id
  stays bound to the first key it was adopted with, also after removal, because the id travels in
  every signature and a changed key under a familiar id is what trust on first use exists to catch.
  The message now says so, and that re-adding the id with its original key works.
- **`log --ref <block id>` answered an empty history with exit `0`** — a silent wrong answer. It
  refuses, as listed under Output changes.
- **`archive import` and `archive verify` accepted a change whose recorded edits do not decode;**
  `archive import` landed it with no warning and `archive verify` reported the archive consistent,
  while `bundle import` already refused the identical change. All three apply the same check.
- **`bundle preview --ref remotes/<name>` always answered "no local history",** even when something
  had been received there, while `bundle import` of the same bundle read the pointer and refused.
  A `remotes/…` name now resolves against what was received; `heads/…` and `tags/…` are unaffected.
- **A path this version of prikk does not accept was reported as damage,** in different words by
  different commands (and, reading stored history, as a roadmap statement about Unicode). Every
  reader and importer now says the same sentence — outside what this version accepts, a newer
  version may have written it — and `doctor` recommends reading the repository with a newer version
  instead of preserving it. Every reader still refused it; only the classification and the
  wording changed (`archive import` and `archive verify` are the exception: see "Fixed —
  `archive import` admitted a patch whose path this version does not accept").
- **`sync pending` and `show` read a rolled-back block's patch, or one orphaned by `received
  remove`, as unsealed,** because they asked whether any ref still reached the block that sealed it
  (the block was never unwritten). A patch sealed by a held block is sealed, whichever ref reaches
  it.
- **`verify` and `doctor` could not see unreached patches and blobs:** a rolled-back or `received
  remove`d block's patch and the blobs its operations name, a claimless accepted patch, a crashed
  or interrupted import's leftover objects. They are counted when no tip, no WAL record, no pending
  patch (with the blobs it names) and no checkpoint snapshot (with the content blobs its manifest
  names) reaches them, as a non-blocking warning; the bytes stay and no command removes them.
- **A crash that left a lock behind was invisible to `doctor`, and the `lock conflict` error did
  not say how to proceed.** `doctor` names every held lock and the error names `prikk unlock`;
  prikk still never steals or expires a lock on its own.

### Changed — `archive verify` reports each carried maintainer key's status in the receiving repository

`archive verify` printed `carried, not adopted` for every key, text and `--format json`'s
`"status"` alike, even for a key the repository running it had adopted. The status is computed
against the repository `archive verify` runs from, never against the archive's own carried trust
policy, and is one of four fixed strings: `adopted` (the same key id and public key are adopted
here), `carried, not adopted` (the key id is not adopted here), `carried, conflicts with an adopted
key` (the key id is adopted here under a different public key), or `carried, not checked against a
repository` (no `.prikk` here, which is silent; or a `.prikk` that is present but unreadable — a
corrupted `FORMAT` marker or trust-policy container — which prints exactly one line to stderr
saying so). A broken receiving repository never fails the command or hides the archive's own
report. The status is reporting only: the archive's internal-consistency verdict and exit code
are unaffected, and trust remains the receiver's own adopted set, never the archive's.

### Added

- **`sync pending --format json`** (`sync-pending-v1`): lists the patches this repository holds
  that a held recognition claim names and no held block seals. Each carries the claim(s) naming it,
  with the claim's `target_block_id` (the block it recognizes, as in `extract-report-v1`),
  `parent_block_ids` (the block(s) it declares as that block's parents, as a list: a merge-shaped
  claim is reported in full, not refused) and its MAINTAINER signature outcome — `sound`,
  `unverifiable` with the reason, or `invalid` (a detected forgery, no MAINTAINER signature, or a
  non-Ed25519 one), reported for that claim alone and never refusing the listing. `"claims"` is
  never empty. The text form (a count and one id per line) keeps its shape.
- **`show --format json` reports each patch's `state`:** `queued`, `pending`, `sealed` or
  `unclaimed` (held, sealed by no block and named by no claim — a hand-made patch accepted without
  a claim, or a crashed or interrupted import's leftover), the same whichever id names the patch,
  including a block's bare id. A pending text edit's path resolves through the claims that name it,
  following a chain of unsealed claims back to a block this repository holds, exactly as `extract
  --claim` walks; `resolved_through_claim_id` names the claim that resolved it, the one the patch names,
  never an earlier link in its chain. A claim with an
  invalid MAINTAINER signature, or whose patches do not fold onto its declared parent, is skipped
  at any link and never makes `show` refuse. Where no claim resolves a path, `unresolved_node_id`
  carries a `reason`, the most specific that applies: an invalid signature, a fold failure, a
  shared-block collision, a cycle, a chain not yet realized, or a merge-shaped claim with no
  mainline.
- **`extract --claim` follows a chain of unsealed recognition claims back to real history.** A
  claim whose declared parent no real block names but another held claim recognizes is walked
  through, link by link, until a block reachable from some branch or received history is reached,
  and the whole chain extracts as one plan. When several held claims recognize the same block, the
  one signed by an adopted key is used and the others are named in the report; with none, or more
  than one, so signed the command refuses rather than guess. A cycle, or a claim declaring more than
  one parent anywhere in the chain, refuses by name. The chain's total length (the real anchor's
  distance from the last trusted checkpoint plus every unsealed claim passed through) is bounded as
  a very old point already is, and `--allow-full-replay` overrides it. The report carries the whole
  chain (see Output changes).
- **`bundle import --format json`** (`bundle-import-report-v1`): the fields the text form prints
  (`ref_name`, `ref_state_id`, `object_count`, `written_object_count`, `merged_object_count`,
  `dropped_signatures`, `recorded_author_key_count`) plus `class`, `ref_state_chain` and
  `pointer_updated` (`false` only for the `already-at-tip` delivery with an older publication
  history). A refusal prints a `refusal-v1` document.
- **`bundle preview` and `bundle import` report a six-value `class`,** from one shared classifier,
  and `ref_state_chain` — how the delivery's own publication history relates to the pointer it
  would replace, independent of the class. `bundle preview` also reports `import_class` and
  `import_ref_state_chain`, what `bundle import` of the identical bytes would do against the
  pointer it would actually write to, which can differ from the `--ref` it was asked to inspect;
  and `sealed_by_signatures`, one entry per signature in `sealed_by`, each with an `outcome`:
  `sound` (adopted and verifies), `unverifiable` (not adopted here) or `invalid` (adopted but does
  not verify — what `bundle import` refuses). It is reported, not trusted, like `sealed_by`, and it
  covers the signatures on the delivered tip: `bundle import` checks every Block and RefState, so
  a `sound` there does not mean the import will admit the delivery.
- **`trust maintainer add --format json`** (`trust-add-v1`: `key_id`, `public_key`, `newly_added`,
  `adopted_count`) prints that and nothing else. For a key id already bound to a different public
  key it prints the `refusal-v1` document listed under Output changes. Without the flag nothing
  changes.

## 0.55.0 — 2026-10-29

### Upgrading

- **`import_bundle`, `verify_bundle`, `preview_bundle`, and `preview_bundle_reporting_anchor`
  (`prikk-store`) now take a `&mut BundleSource` instead of `bytes: &[u8]`.** Wrap an owned
  `Vec<u8>` in `BundleSource::Buffered(std::io::Cursor::new(bytes))` for the identical behavior
  the old signature gave; hand `BundleSource::File(std::fs::File::open(path)?)` for a real
  seekable file to get this release's own streaming behavior instead.
- **`ExtractRefusalKind` (`prikk-store`) is now `#[non_exhaustive]`,** having gained a variant
  (`ClaimParentNotSealed`) for the first time since it shipped. An exhaustive `match` over it
  needs a wildcard arm (`_ => ...`) to keep compiling, now and across any release that adds
  another refusal id.

### Output changes

- **`extract` refuses a destination inside the repository.** The target, and its temporary
  sibling, must resolve outside the repository's own root (`.prikk/` included) — compared by
  identity, never by spelling, so a relative path, a path reached through `..`, a symlinked
  parent, or a differently-cased or short-name spelling of the root on Windows all refuse the
  same way a plain path inside the worktree does. The new `refusal-v1` id is
  `destination-inside-repository`.
- **`extract --claim` on a claim whose own declared parent has not been sealed or received yet
  now refuses `claim-parent-not-sealed`,** naming the claim and its declared parent, instead of
  `damaged-repository` — the repository was never damaged in this case; the parent simply has not
  arrived.
- **A damaged bundle's own "ran out of bytes" refusal reads differently** for `bundle import`,
  `bundle verify`, and `bundle preview` alike: `error: malformed persisted data: unexpected end of
  bundle: failed to fill whole buffer`, where 0.54.x said `error: malformed persisted data:
  unexpected end of record`. Both describe the same thing — the file is shorter than what it
  itself declares — in the words of this release's own streaming reader rather than the old
  in-memory decoder's.
- **A field whose own declared length is larger than the bundle's own declared total size now
  names that size**, for the same three commands: `error: malformed persisted data: bundle
  declares a 536870912-byte field, over the bundle's own declared total size`, where 0.54.x said
  only `error: malformed persisted data: unexpected end of record` — no size named. This is the
  bundle's own header fields (the ref name, an author key id, the manifest's own strings), checked
  against the bundle's declared size before the field is read at all, not an object's own content,
  which was already bounded this way before 0.55.0.

### Fixed

- **The Windows uninstaller left an empty `Path` value where none existed before install,** when
  this installer's own entry was the only one present. The installer's own marker now records
  whether it created the value from nothing; the uninstaller deletes the value only when the
  marker says so and nothing else remains in it. Any other value, or a marker from an older
  install with no such record, is left exactly as it already was.

### Changed — `verify` and `bundle import` now take time in proportion to the number of objects

`verify` and `bundle import` used to slow down faster than the repository grew: twice the objects
could cost more than twice the time. Both now take time in proportion to the number of objects,
by keeping a small id-to-position lookup alongside the existing list of objects — it costs about
48 bytes of memory per object stored, in exchange for that lookup never getting slower as the
repository grows.

**Measured, release build, tmpfs, interleaved before/after samples, one commit of N × 4 KiB
files**:

| objects | `verify` before | `verify` after | `bundle import` before | `bundle import` after |
|---|---|---|---|---|
| 1,000 | 0.028–0.030 s | 0.027–0.029 s | 0.045–0.046 s | 0.045–0.046 s |
| 10,000 | 0.309–0.336 s | 0.268–0.271 s | 0.499–0.513 s | 0.443–0.444 s |
| 30,000 | 1.324–1.375 s | 0.816–0.822 s | 2.048–2.093 s | 1.318–1.321 s |

At 100,000 objects, `verify` goes from about 9 s to about 3 s (tmpfs).

### Changed — writing to a repository syncs less to disk

Writing to a repository now makes fewer sync calls to disk, confirming the same durability with
less overhead — even a single write is affected, and `commit`, `bundle import`, `sync accept`,
publishing a ref, and changing trusted maintainers, which each write several things in one call,
are affected most. Nothing about what survives a crash changes: every write is still durable
before the next one begins.

**Measured on real disk, release build, alternated before/after rounds, one commit or import of
1,000 files/objects**:

| | before | after |
|---|---|---|
| `commit` | 16.0–19.8 s | 7.4–14.1 s |
| `bundle import` | 18.0–36.3 s | 7.2–14.0 s |

About twice as fast; the disk is noisy, but the direction held in every round.

### Changed — `bundle import`, `bundle verify`, and `bundle preview` against a regular file no longer buffer the whole bundle

All three used to read a bundle file whole into memory before doing anything else, decode every
object into a second copy, and (for `verify`/`preview`) build a third, separate lookup copy on top
of that — several multiples of the whole bundle's own size, regardless of which single object
actually mattered. Against a regular file (not a pipe or FIFO), all three now read the open file in
place instead: `bundle import` decides and writes one object at a time, from the bytes it already
read wherever that is sound, rather than re-encoding them; `bundle verify` decodes one object at a
time and keeps nothing past its own turn, the same shape as `import`; `bundle preview` decodes
straight into its one lookup copy as it reads, never building that copy as a second pass over an
already-decoded set. A pipe or FIFO input to any of the three is unchanged — still read into memory
in full, since a non-seekable input cannot be read twice.

`bundle import` and `bundle verify` now both follow roughly the size of the largest single object a
bundle carries, not the whole bundle — `verify`'s own peak is in fact a little lower than
`import`'s, since it never writes. `bundle preview` is closer to that shape than it first looks: its
own reader reads an object by seeking to its own range rather than holding the whole bundle
decoded, and now also stops keeping a decoded `Blob` after reading it — a `Blob` carries a file's
own content, not closure metadata, and holding every one read ends up holding the bundle again, one
blob at a time. What is left afterward is the comparison's own real working set: for a bundle that
creates many files at once, the comparison genuinely holds each file's own content once while it
decides what changed, so its own peak still grows with how much a bundle actually changes, not with
the bundle's own size on disk — for one single large object, the two are the same thing, and
`preview`'s own peak there now sits close to `import`/`verify`'s own figure on the identical bundle.

**Measured, release build, peak RSS only, against `main` before this work began, the same three
fixtures used for all three commands:**

| fixture | `bundle import` before → after | `bundle verify` before → after | `bundle preview` before → after |
|---|---|---|---|
| one 16 MiB object (one 16 MiB bundle) | 103,956 → 71,100–71,308 KiB | 53,540 → 37,260–37,512 KiB | 87,504 → 38,340–38,812 KiB |
| one commit of 9,997 × 4 KiB files (10,001 objects, a 42 MiB bundle) | 186,368 → 23,192 KiB | 140,676 → 18,724 KiB | 185,536 → 63,240–65,136 KiB |
| a mixed commit of 524 files, 2 KiB–2 MiB each (a 158 MiB bundle) | 658,796 → 14,620 KiB | 489,872 → 12,400 KiB | 642,096–642,580 → 165,320–165,916 KiB |

`import`'s and `verify`'s own peaks barely move between the many-small-objects and mixed shapes
(both dominated by their largest single object, 4 KiB and ~2 MiB respectively). `bundle preview`
moves too, in the same direction, but not as far — on the single 16 MiB object it lands within a
few MiB of `import`/`verify`'s own figure; on the two many-file shapes, where a preview into an
empty repository creates every file at once, it still holds noticeably more, because holding each
newly created file's own content once for the duration of that comparison is real, counted work,
not a leftover copy of the bundle.

**Wall time, release build, alternated before/after samples:**

one commit of 9,997 × 4 KiB files (10,001 objects), tmpfs, `bundle import`:

| round | before | after |
|---|---|---|
| 1 | 0.4164 s | 0.4530 s |
| 2 | 0.4260 s | 0.4494 s |
| 3 | 0.4275 s | 0.4526 s |

About 6–8% slower, from reading and decoding each object a second time rather than keeping a copy
in memory across the whole operation. On the `/home` disk, one clean alternated round showed no
real difference (30.15 s before, 30.57 s after).

`bundle preview`, release build, alternated samples on tmpfs, the same three fixtures above (peak
RSS repeated for comparison):

| fixture | peak RSS before → after | wall time before → after |
|---|---|---|
| one 16 MiB object | 86,876–87,212 → 38,340–38,812 KiB | 0.033–0.034 s → 0.041–0.042 s |
| 9,997 × 4 KiB files (10,001 objects) | 185,068–186,576 → 63,240–65,136 KiB | 0.090–0.107 s → 0.107–0.114 s |
| 524 files, 2 KiB–2 MiB mixed | 642,096–642,580 → 165,320–165,916 KiB | 0.185–0.186 s → 0.202 s |

A few percent to about 20% slower, from re-reading each `Blob` fresh instead of decoding it once and
keeping it — small against the memory this gives back, and the re-read pattern measured here (each
blob read at most a handful of times per `preview` call, since the same content can legitimately be
named by more than one path) never grew enough to need a bounded cache instead of simply never
caching a `Blob` at all.

## 0.54.1 — 2026-10-24

### Fixed

- **The Windows installer refused an ordinary x64 machine under Windows PowerShell 5.1, found on a
  real Windows 11 machine.** Its architecture check read
  `[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture`; on that machine the
  property resolved to nothing without raising an exception, so the installer's own fallback never
  ran, and it refused to install with an empty architecture value in its own error message. It now
  decides from Windows' own processor environment variables (`PROCESSOR_ARCHITEW6432`, falling back
  to `PROCESSOR_ARCHITECTURE`) instead of any .NET API. On ARM64 Windows it installs the x64 build,
  which runs under Windows' own x64 emulation, and says so in one line before downloading.

## 0.54.0 — 2026-10-24

### Security

- **0.52.0's own `### Security` entry said a repository that had imported under its 0.51.0 defect
  kept a ref signed by an unadopted key failing `verify`'s publication-trust check forever, with no
  command that removed stored objects at all.** That is no longer the whole picture: an object
  nothing reaches any more is now reported as a non-blocking warning instead of failing `verify`
  (see Output changes), and `prikk received remove` can now take a received pointer out on purpose
  — the pointer can always be removed; what nothing else reaches becomes unreached, and what is
  still reached elsewhere stays reached and is checked exactly as before (see Added). What still
  holds: no command deletes the bytes themselves, either way — a `.prikk/` copy taken before the
  import remains the only way to actually remove them.

### Output changes

- **`verify` no longer fails forever on a stored `Block`/`RefState` that nothing in committed
  state reaches any more (RFC 164 Rule E).** Before 0.54.0, every `Block` and `RefState`
  had its publication trust checked regardless of reachability, so content imported under a key
  this repository never adopted kept failing `verify`'s publication-trust check even after the
  received pointer that named it was replaced by a later, sound import (0.52.0's own documented
  Security limitation, `docs/src/reference/current-state.md`). Now, an object reachable through no
  local ref, received pointer, queued patch, or sealed block descending from them has its trust
  check skipped and is reported instead as a counted, non-blocking **unreached object** warning —
  the identical "nothing reaches it" test `UnreferencedRemnant` already applies to a dangling
  *reference*, now applied to the object itself. `verify`'s own exit code stays `0` on this alone.
  **Nothing is deleted** — the bytes stay, and no command removes them yet. Before, with an
  unadopted-key import whose pointer has been replaced: `error: repository has publication-trust
  issues` (exit `1`). After: exit `0`, with `unreached objects: N` and one warning line per
  object. `--format json` gains an additive `unreached_objects` array (`object_id`/`object_type`
  per entry); `unreferenced_remnants` is not retroactively added to the JSON schema by this change.
  While a received pointer is still present, everything it reaches stays reached and `verify`
  keeps failing on it exactly as before — this changes nothing for an import that has not yet been
  superseded. **`verify` prints the `unreached objects: N` count line on every run, the same as
  `unreferenced remnants: N`** — including `N = 0` — with the explanation carried only on the
  per-object warning lines below it, not repeated on the count line itself.

### Fixed

- **`cargo binstall` could not install prikk's Windows release** (found by stikk's letter 022).
  `[package.metadata.binstall]` named `prikk-{ target }.tar.gz`/`pkg-fmt = "tgz"` for every target,
  but the Windows release asset is a `.zip` holding `prikk.exe` at its root. Measured 2026-10-20:
  `cargo binstall --dry-run --disable-strategies compile,quick-install --targets
  x86_64-pc-windows-msvc prikk@0.53.0` failed ("Fallback to cargo-install is disabled"); the Linux
  target already succeeded. Fixed by a
  `[package.metadata.binstall.overrides.x86_64-pc-windows-msvc]` section naming the `.zip` asset
  and `pkg-fmt = "zip"`; confirmed green with the same dry-run command.
- **`prikk show <block-id>`, in both its text and `--format json` output, failed with `lifecycle
  replay: blob … required for a state effect is missing` on the second consecutive `EditText` of the
  same file, and every one after** (measured directly by reverting the fix and
  re-running the regression test added for it — the first edit's own preimage is always a real,
  stored `CreateFile` blob, so the gap could never show up any earlier than the second edit).
  `show`'s own block-reading path folded a block's patches over its parent's state starting from an
  empty text cache, with no rebuild of text
  that an earlier edit produced but never separately stored — a deliberate storage optimization
  elsewhere in this codebase: `EditText` never writes a fresh `Blob` object, only the file's
  original `CreateFile` does. The queue's own equivalent fold already carried this rebuild; `show`'s
  sealed-block fold did not. Introduced at `052e6c45` (0.52.0, stikk 020); shipped in both 0.52.0
  and 0.53.0. **The stored history itself was always sound** — nothing was lost or corrupted, and
  `prikk verify` was never affected: it already exited `0`, correctly, the whole time. This was a
  read-path bug in `show` alone, now fixed by sharing the queue's own materialize-and-retry fallback
  with `show`'s own sealed-block fold.

### Changed

- **A commit reads the queue twice, not three times.** `commit` held the active-session lock
  across three full decodes of `queue.wal`: the publication-cleanup precondition's own replay, the
  commit's own `active_replay`, and the append's own replay (which stays — the pre-append check
  immediately before the durable write). The first two now share one decode, taken at the
  precondition's own existing decode point — the same checks, in the same order, producing the
  same refusal text — and handed back to the commit instead of taken a second time. Measured
  (one-file commit, `queue.wal` fully decoded): 100 queued commits, 107,074 bytes (was 157,046);
  800 queued commits, 808,781 bytes (was 1,209,605).

### Added

- **`prikk extract (--ref <ref|block-id>|--claim <claim-id>) <dir> [--allow-full-replay] [--plan-only]
  [--max-bytes N] [--max-files N] [--format json]`**: writes
  every file at a point into a new directory that does not exist yet — no repository history, no
  worktree state. 0.54.0 does not refuse a destination path inside the repository; choose one
  outside it, because the next `commit --from-worktree` would pick up the extracted files as
  worktree content. Unlike `cat`/`tree`, which may display any snapshot that merely decodes correctly,
  `extract` **anchors only where a writer would** — the identical admitted-anchor rule
  (`AnchorTrust::admit`) `checkout`'s own worktree writes already use, under its own new
  `AnchorSite::Extract` — because its own output is what a CI job tests and what a forge serves for
  download. A `remotes/…` ref under a key this repository has not adopted therefore always replays
  fully from its own genesis; a cheap pre-walk over Block envelopes alone (never a Patch, never a
  file-content Blob) measures the distance to the nearest admitted snapshot first, and refuses by
  name — naming the distance found — once that distance exceeds this repository's own checkpoint
  cadence (63 blocks), unless `--allow-full-replay` is given. Every file whose content has not
  changed since the admitted anchor is streamed straight from its stored blob id, one file at a time,
  never held resident past that one file's own size; only a text file an `EditText` has touched since
  the anchor is held resident, from its first such edit onward; a path renamed after the anchor still
  streams from its unchanged content, at its new path, tracked by node identity rather than path.
  Write safety: the point's own resolved paths are refused together on any case-insensitive
  collision, before the first byte is written; the target directory must not already exist; every
  file is written into a temporary sibling (`<dir>.prikk-extract-tmp`) first, which refuses by name
  rather than reusing or deleting one left by an interrupted earlier run; the sibling becomes the
  real target only through one no-replace rename (`rustix::fs::renameat_with(...,
  RenameFlags::NOREPLACE)` on Linux/macOS, `MoveFileExW` with `MOVEFILE_WRITE_THROUGH` and without
  `MOVEFILE_REPLACE_EXISTING` on Windows), so an existing target is never silently replaced. Every
  file is `fsync`'d as it is written, and on Linux/macOS every directory in the temporary sibling's
  own tree is synced before the rename and the target's parent directory is synced after it, so a
  crash either leaves only the (incomplete) temporary sibling or the complete target, never
  something in between. `provisional: yes|no` says whether an admitted anchor was actually found and
  used, or the replay fell back to a full genesis replay instead. Never writes into the repository:
  no lock, cache, marker, or worktree write anywhere in the command. A binary file created or
  replaced after the anchor has its new content's kind checked once, during replay, the same
  validation `cat`/`tree`'s own shared replay always makes — a patch's own claim about a blob's kind
  is not proof, and `extract`'s streamed replay must refuse history that fails this exactly as the
  shared replay does, not silently stream the wrong bytes. A standing differential test now
  confirms, over a range of histories including renames, merges and a two-file swap, that
  `extract`'s own replay produces exactly the state the shared replay (`cat`/`tree`'s own) does, and
  that every malformed-operation shape the shared replay refuses (one per operation kind) is refused
  by `extract` too. It also adds: `--plan-only`, reporting the point's own file count, total bytes
  and `provisional` without writing anything; `--max-bytes`/`--max-files`, refusing the whole point
  by name before the first byte is written (learning the point's own size this way costs what it
  costs — the pre-walk's own cheap bound against unbounded history depth is unchanged and unrelated);
  `--format json` (`extract-report-v1`), following `tree`'s own hand-rolled JSON convention; and
  `--claim <claim-id>` (mutually exclusive with `--ref`), previewing a pending `RecognitionClaim` —
  the same id `sync seal --claim` takes — as if its own patches were sealed onto its own declared
  parent, through `derive_next_state_for_candidate` (read-only, under its own new
  `AnchorSite::ExtractClaim`), never sealing anything; a claim declaring more than one parent (built
  from an ancestor `Merge` block) is refused by name, since nothing in the claim itself says which
  parent is mainline. Measured against the real, shipped implementation: peak memory tracks roughly
  twice the largest single file actually read (`BlobPayload::decode_canonical` copies a blob's
  content into a fresh buffer rather than reusing the envelope's own already-read bytes), not the
  point's own total content size (`docs/src/reference/current-state.md`). **`--claim` also takes the
  identical pre-walk distance bound as `--ref`/a bare block id** (over the claimed parent's own
  chain, under its own `AnchorSite::ExtractClaim`), refusing by name past the trusted distance
  unless `--allow-full-replay` is given — not wired through when `--claim` first shipped. **`--claim`'s
  own whole-command peak memory follows the identical "roughly twice the largest file read" rule as
  `--ref`/a bare block id — no anomaly** (`docs/src/reference/current-state.md`): its own derivation
  step alone (`prepare_extract_plan_for_claim`, not `patch_replay::extract`'s own block-chain replay)
  costs a modest amount more than the ref/block-id path's own equivalent planning step (about
  1.1–1.3x, measured — `StoreBackedResolver::blob_kind` fully decodes a Blob's payload once per
  folded `CreateFile`/`ReplaceBinary`, the same double-buffer, and the claim's own one extra
  `CreateFile` pays it once more), but that is small next to the one dominant cost every path shares:
  streaming the point's own largest file once. **`--plan-only` costs the same as a real write, not
  less** — it reads every file once to measure it, matching a real write's own cost, and only skips
  the write itself; worth stating plainly since it is meant as a size-first report. `--format json`'s own point
  is now carried under one fixed key, `point` (with a new `point_kind` field for `"ref"`/`"block"`/
  `"claim"`), the same key `tree`'s own `tree-listing-v1`/`cat`'s own `path-content-v1` already use,
  rather than a dynamic key. This also completes `extract-report-v1` and adds this project's first
  machine-readable refusal document. `largest_file_bytes` (the single largest entry's own byte length) is
  now always present, in the JSON report and in `--plan-only`'s text (`largest file: N bytes`); so is
  `claim_parent_block_id` (`null` unless `point_kind` is `"claim"`, in which case it names the block the
  claim's own patches would be sealed onto — distinct from `target_block_id`, the block the claim
  *recognizes*; no command printed a claim's own parent until now). Under `--format json`, every
  refusal that exits `1` (never a usage error, exit `2`, which prints no document) now also writes one
  `refusal-v1` JSON document to stdout — stderr's own text and every exit code are entirely unchanged —
  naming one of thirteen stable ids (`over-max-bytes`, `over-max-files`, `destination-exists`,
  `temporary-sibling-exists`, `point-not-found`, `claim-not-found`, `not-a-claim`,
  `claim-has-several-parents`, `case-collision`, `no-checkpoint-in-reach`, `not-a-repository`,
  `damaged-repository`, `io-failure`), exhaustive by construction (an enum with one variant per id,
  matched with no wildcard, so a fourteenth refusal cannot go unclassified) — this also adds
  `not-a-repository` and a structural catch at `extract`'s own command boundary, so a refusal reached by a
  path not yet classified at its own raise site still gets a document instead of silently printing nothing;
  an unreadable current-branch pointer falls through this catch as `damaged-repository`.
  `no-checkpoint-in-reach` alone also carries a `reason` — one cause at a time: the first blocker the
  admitted-anchor search meets in reach, not necessarily the only one; fix it and run again, and the next
  refusal (if any) names the next cause. In priority order: `signer-not-adopted`, a
  recorded checkpoint whose signer this repository has not adopted; `not-recorded`, a checkpoint in reach
  never recorded by `verify`/`seal`; or `no-checkpoint`, none at all — new plumbing through
  `AnchorTrust::admit`'s own `NotUsable` answer and the pre-walk's own search, not merely a relabeling.
  Two refusals are also reclassified: an unknown claim id, which used to read `integrity error`, and a
  block id passed as `--claim`, which used to read `object type mismatch` straight from `read_typed`'s own
  shared default — both are now `Precondition`, named `claim-not-found`/`not-a-claim`, without changing
  `read_typed` itself. `refusal-v1` is `extract`'s own document today, designed as this project's reusable
  form for a JSON refusal, for other commands to adopt when next touched.
- **`prikk received remove <remotes/…> [--plan-only]`**: removes one
  received ref's own pointer — the ref itself, not what it reached — from the container `bundle
  import`/`archive import` write and `cat`/`tree`/`checkout`/`extract` read at a bare `remotes/…`
  point. The objects the pointer reached are not deleted by this command: they stay exactly as they
  were, and once nothing reaches them any more, `prikk verify` reports them as an unreached object
  (a non-blocking note, not a failure). `--plan-only`
  reports what a real run would remove — the pointer's own current target, or that there is nothing
  named — writing nothing; it still takes the container's lock for the duration of the read, the
  same reason `compact`'s own `--plan-only` does (an operator acts on what a preview reports), and
  releases it once the read is done. A real run reports the recovery-log run id it saved under:
  `prikk doctor --recovery-restore <id>` brings the removed pointer back, as long as nothing has
  written to the same container since — a later, sound re-import of the identical name makes the
  restore refuse by name, rather than silently discarding the re-import's own newer data. Refuses a
  name that does not start with `remotes/`, a name with no received pointer, a damaged received
  index, and while any other writer of the same container (`compact`, `bundle import`, `archive
  import`, `archive export`, `doctor --repair-tails`, or a recovery-log restore) holds its lock.
  Either way — removed, or later restored — the bytes a pointer once reached are never themselves
  deleted; the only way to actually remove them is a `.prikk/` copy of the repository taken before
  the import that brought them in.
- **`install.ps1`/`uninstall.ps1`**: a Windows
  installer and uninstaller, generated by `generate-installer` exactly as `install.sh`/`uninstall.sh`
  are, run as the one-line `irm .../install.ps1 | iex`. The whole body runs inside one `& { ... }`
  script block and raises `throw` rather than `exit`, so a failed `iex` run unwinds without closing
  the caller's own interactive session. `PATH` is read and written through the raw `HKCU\Environment`
  registry value (never `[Environment]::Get/SetEnvironmentVariable`), preserving an existing
  `%VAR%`-style entry and the value's own registry kind rather than collapsing it to a literal,
  expanded string; the install directory is added to the user `PATH` without prompting, and a marker
  file gates `uninstall.ps1`'s removal of that entry to only the one this installer itself added.
  Proven on CI under both Windows PowerShell 5.1 and PowerShell 7.
- **`prikk`/`prikk-bin` on the AUR**: published and kept current
  automatically by the release workflow's `aur-build`/`aur-push` jobs, two PKGBUILDs generated and pushed per tagged
  release, never hand-maintained. `prikk` builds from the signed source tag: its PKGBUILD names the release key, and
  `makepkg` refuses to build unless the tag's signature verifies against it. `prikk-bin` installs the prebuilt binary
  instead, checksum-verified only, no key needed.

## 0.53.0 — 2026-10-18

### Output changes

- **`checkout`'s refusing modes stop saying a branch with queued, unsealed commits "does not
  exist"** (RFC 147 §2i): `--snapshot-plan`, `--snapshot-materialize`,
  `--patch-plan`, `--patch-materialize`, `--patch-delete-plan` and `--patch-materialize-delete`
  all still refuse — there is no sealed block yet to plan from or write — but now say so
  accurately, keeping the same precondition class. Before: `error: precondition not met: ref
  heads/main does not exist in this repository`. After: `error: precondition not met: heads/main
  has no sealed block yet (N commit(s) queued) — \`prikk seal\` publishes it`. A ref that was
  never created at all still says "does not exist";
  a destination holding only a received `remotes/` twin still gets that more specific refusal.
  `--plan-only`'s own note, unaffected in substance (it already answered this state correctly),
  changes wording to the user's own word, "seal": before, `note: publish a ref before checkout
  can target a block`; after, `` note: `prikk seal` publishes a ref before checkout can target a
  block ``.
- **A cold `commit` no longer refuses over a historical blob damaged on disk, below the nearest
  checkpoint, when the commit's own change to that file does not need the damaged bytes**
  (RFC 159 ruling C1, extended from `seal` to `commit`): the cold baseline now derives from the
  nearest checkpoint this repository has sealed or verified under an adopted maintainer key, and a
  state root (and a checkpoint's own manifest) commits to a file's blob *id*, never its bytes.
  **Measured, each below an admitted checkpoint**: a commit that edits that file as text still
  refuses (reading the old text to apply the edit); a commit that replaces it, appends to it
  (binary), deletes it, renames it (a declared move never reads old content either), or touches a
  different file entirely all succeed. `verify` reports the damage in every succeeding case. With no
  admitted checkpoint in reach, every one of these still refuses, unchanged.

### Changed — a cold commit no longer reads every stored file

A `commit` whose baseline could not be served from the incremental cache — a branch switch, a step the cache's own
one-block fold cannot take (two seals since the last resolution, or the new block being a merge block), or a
missing or damaged `lifecycle-state.v1` specifically — derived that baseline by replaying the whole lineage from
genesis, reading every historical file's blob just to re-derive its kind: 1 MiB of stored content read 1.06 MB,
16 MiB read 16.8 MB, 64 MiB read 67.1 MB. A cold `commit` now derives from the nearest checkpoint this repository
has itself sealed or verified under an adopted maintainer key — the same anchor `seal`, `merge` and `sync seal`
already use (0.48.0, RFC 159).

**The cost is flat only exactly at a checkpoint; between checkpoints it follows the content added since the
nearest one, up to 63 blocks.** Measured, one 1 MiB file rewritten and sealed each generation, a cold commit after
each sealed generation shown (0.53.0 against 0.52.0, release build, time in ms / peak RSS in KiB):

| generation | 1 | 32 | 63 | 64 | 65 (a new checkpoint) | 70 |
|---|---:|---:|---:|---:|---:|---:|
| 0.53.0 | 16 / 11,888 | 81 / 12,104 | 144 / 11,844 | 146 / 11,888 | 14 / 11,876 | 26 / 11,888 |
| 0.52.0 | 18 / 11,696 | 80 / 12,380 | 144 / 11,888 | 146 / 12,160 | 149 / 12,040 | 157 / 11,984 |

Both binaries pay the same cost up to the next checkpoint (neither has one yet to anchor to); 0.53.0 drops once a
new checkpoint exists (generation 65), while 0.52.0 never does. Peak memory is the same on both here, because
neither ever holds more than one 1 MiB file at a time.

**What still runs in full:** every 64th baseline resolution (the forced reanchor, which always re-derives from the
objects, never from an anchor, so a wrong entry is bounded and corrected); a repository with no admitted checkpoint
in reach (one that has only ever received history, before its first local `seal` or `verify`); and `verify`, which
never anchors. **A restore, a fresh clone, or deleting the whole `.prikk/cache/` directory also removes the
checkpoint record itself** (`.prikk/cache/replay-verified-blocks.v1`, not only the incremental cache this entry
fixes), so a cold commit there costs what it did in 0.52.0 until the next `prikk verify` or `seal` rebuilds the
record (measured: 32 ms at 16 MiB stored immediately after deleting `.prikk/cache/`, 1 ms on the commit right
after a `verify` rebuilds the record). The every-64th forced derivation is counted in the cache file itself, so
this bound holds only while a cache file is present; after a restore or a deleted `.prikk/cache/`, it resumes
counting from the next commit that rebuilds the cache.

**The exceptions, stated separately above** (`### Output changes`): below the checkpoint, a cold, anchored
`commit` can now succeed over a historical file's blob damaged on disk, for most kinds of change to it.

### Changed — a commit reads the queue three times, not four

Every commit read the already-queued WAL in full, under one held lock, four times: the publication-cleanup check
(is a prior `seal`'s own drain of this queue still incomplete?), the authoring read (feeding the tail/damage check,
the active-queue limit, the commit-witness classification, and the baseline fold over already-queued patches), the
pre-append check immediately before the durable write (the tail is clean, no record is damaged anywhere in the
queue, the next sequence number, an idempotent retry), and a fourth, redundant decode that ran no check of its
own — it existed only to fold the commit witness's own running hash (RFC 166) from bytes the second read had
already decoded moments earlier. That fourth read is now gone: the witness folds over the records the pre-append
check already holds. The three reads that remain each still do real work, and the cost stays linear in the queue's
own length on purpose, so that a damaged queued commit is always noticed before more work is stacked on top of it.
Measured at 100 / 800 / 3,200 queued commits: 207,555 / 1,610,968 / 6,422,700 bytes before, 157,046 / 1,209,605 /
4,818,404 bytes after — about 25% fewer bytes at every depth.

## 0.52.0 — 2026-10-15

### Security

- **A crafted or corrupted archive could carry a branch ref that resolved to the wrong kind of
  object, or whose own ref log disagreed with its refs, and 0.51.0's `archive verify`/
  `archive import` accepted it anyway** (affected: 0.51.0 only — the `archive` subsystem first
  shipped there). Demonstrated on the published `0.51.0` binary: a branch `RefState` whose own
  target names a carried `Blob`, not a `Block`, passes `archive verify` (`reference closure
  sound: true`, exit 0) and `archive import --adopt` writes the carried blob and ref state into a
  fresh destination, before that destination's own `prikk verify` catches the divergence
  afterward. The carried ref log was never read at all, so a ref whose log disagreed with its own
  current state passed unchecked too. **No trust is conferred either way**: import never adopts a
  signing key on its own, and the destination's own, separately-adopted trust set — never this
  archive's own carried record — is what a later `prikk verify` checks a signature against.
  Nothing outside the destination repository is affected. **A repository that imported such an
  archive with 0.51.0 keeps what it wrote.** From 0.52.0 its `verify` names the received ref; a
  later sound import of that ref replaces the pointer, but the objects stay, and one signed by a
  key this repository never adopted keeps failing `verify`'s publication-trust check — prikk has
  no command that removes stored objects. A copy of `.prikk/` taken before the import is the way
  back. **Upgrade. No advisory.** See the `### Fixed` entry below for the full fix.

### Upgrading

- **`prikk trust maintainer check` now exits `1` when the key is not trusted, where it exited `0`
  whichever way the question resolved before** (RFC 138 §7.2, amended). A script that only ran
  `check` to print the trust answer under `set -e` now stops at an untrusted key instead of
  continuing past it; `check && …` now proceeds only for a trusted key. `--format json` still
  tells "not trusted" from "cannot answer" apart, via the answer object.
- **A repository holding any object over 256 MiB can no longer be archived or bundled at all.**
  `archive export`/`bundle export` now refuse up front, naming the bound, where before they wrote
  a file that only `archive verify`/`archive import` (or a bundle's own `import`) would later
  refuse. A copy of the repository's own `.prikk/` directory is the way to back up a repository in
  this state (`docs/src/reference/current-state.md`).

### Output changes

- `archive verify --format json`'s own `closure.ok` (and the matching prose, `reference closure
  sound:`) now reads `false`, and `damaged` gains entries, for two shapes 0.51.0's own untyped
  check accepted: a branch ref whose target is not a `Block`, and a ref whose carried log
  disagrees with it. See the `### Security` and `### Fixed` entries.
- `archive verify --format json` gains an additive `unreferenced_remnants` key: a carried Block's
  own missing parent, patch, or snapshot reference, when no carried local or received ref reaches
  that Block (RFC 164 Rule E) — harmless by construction, named rather than silently dropped.
  `archive verify`'s own prose gains the matching line, the store's own existing `remnant_warning`
  wording, unchanged from what a live repository's own `prikk verify` already prints for the
  identical condition.
- **An object container's own interrupted-append warning no longer says *"damage, not a torn
  tail"***: an object-type container (`Patch`, `Block`, `RefState`, `Tag`, `Attestation`, `Blob`,
  `RecognitionClaim`) is append-only and never compacted, so a crash mid-append there is an ordinary,
  harmless interrupted append — `prikk verify` already classified it that way (a warning, never a
  failure), but the embedded text contradicted its own classification. It now reads as an
  interrupted append, consistent with the wording `archive verify` already used for the identical
  shape. Every other reader this message's own text still serves (the WAL, the trust policy, the
  received index, the pointer index, the object index, the ref log, the author key index) is
  unchanged: for those, this same byte shape usually does mean real damage.
- **The signature-count note drops its trailing clause** (*"— not a weaker check, the step that was
  always going to check them for real"*), redundant with the sentence immediately before it.
- **`archive export`/`archive verify`'s own `tool version:` prose line no longer prints an archive's
  own carried `tool_version` string whole** — a crafted archive can set it to anything. It now shows
  the first 200 characters, control characters escaped, then `"... (N bytes)"` naming the real
  total, when the value is longer than that. `--format json` is unaffected: the full value, already
  escaped, still appears there.
- **In `show-report-v1`, a sealed block's earlier patch can now name a different path than before**
  (stikk 020): a path where a later patch in the same block renames or deletes the node, where it
  previously named the later name, or `unresolved_node_id`, respectively. See the `### Fixed` entry
  below.
- **`prikk trust maintainer check` exits 1 when the key is not trusted (was 0)**; a script that ran
  it only to print the answer under `set -e` now stops there. See the `### Changed` entry below.
- **An object container's own checksum-mismatch message, when it is actually an interrupted append**
  (a torn frame a later write genuinely finished past, RFC 162 rule 2) **no longer reads like
  damage, and no longer loses the evidence that it is harmless.** Both a live repository's own
  `prikk verify` and `archive verify` share the identical underlying text (0.52.0 step 2's shared
  decode primitive); before this round, both printed the same sentence for this shape as for the
  genuinely damaged case — before: `container checksum mismatch at byte offset N`. After: `the
  frame at byte offset N claims bytes that a later sound frame at byte offset M already uses` —
  naming the later sound frame's own offset as the proof, with the verdict ("not damage" / "a
  harmless remnant") carried by each reader's own wrapper rather than baked into the shared text
  (a release-prep wording pass: the earlier phrasing, ending its own text in *"…: an interrupted
  append, not damage"*, read confusingly once each wrapper added its own verdict on top — "not
  damage" beside "not a harmless remnant until repaired," or "interrupted append" printed twice).
  The store's own `verify` line for a case where nothing still needs the object now reads:
  `warning: interrupted append in Blob at <path>#N: the frame at byte offset N claims bytes that a
  later sound frame at byte offset M already uses; connectivity finds nothing that still needs it,
  so it is a harmless remnant, not damage`. The archive's own line now reads: `interrupted append:
  the frame at byte offset N claims bytes that a later sound frame at byte offset M already uses;
  not imported` — no doubled "interrupted append," and no doubled offset (the shared primitive
  already names its own offset in every message it produces, so the archive no longer adds one of
  its own on top).
- **`archive verify`'s own damage/interrupted-append lines now always name the frame's own byte
  offset, and the interrupted-append text is the identical base sentence a live repository's own
  `prikk verify` would give the same shape** (0.52.0 step 2, RFC 155 §9.4): the archive's
  object-container classification now runs through the same shared primitive the store's own
  `prikk verify` does, rather than a second, hand-maintained copy of the identical rule. One shape's
  own line changes in substance, not only in wording: a checksum-mismatched frame later overrun by a
  sound write used to read *"interrupted append at byte offset N — a later write already completed
  past this frame's own claimed end; not imported"*; it now reads *"interrupted append: byte offset
  N: container checksum mismatch at byte offset N; not imported"* — the store's own base text for
  that shape, with the archive's own offset and context layered on top, rather than an independently
  invented sentence that could drift from what the store itself says about the identical bytes.
- **`prikk verify`'s prose now names a failed received ref, by name, with its real cause** — before,
  a destination holding a damaged received ref (for example, after `archive import` lands one from a
  crafted or corrupted archive, exactly the `### Security` shape above) exited `1` with *"see item
  outcomes above"*, but no line anywhere said which ref failed or why: `received refs: N` never
  distinguished a failed one from a sound one, and the generic verdict line pointed at nothing. It
  now reads `received refs: N, M failed`, followed by `received ref <name>: failed: <message>` for
  each one, the same way a failed local ref already names itself. See the `### Fixed` entry below.

### Fixed — `verify` counted a failed received ref toward its own exit status without ever naming it

- **A destination repository holding a structurally damaged received ref (its target resolving to
  the wrong kind of object, or to nothing at all) already failed `prikk verify` — the failure was
  counted correctly — but the prose never said which received ref it was, or why.** `ref items: N
  scanned, M failed` stayed clean, because the check lived in a separate field
  (`received_ref_item_outcomes`) the prose never read; the `received-ref <name>: <id>` lines came
  from an unrelated loop that only ever listed pointers, carrying a comment (stale since RFC 115
  Stage 3 added the check) claiming received refs were never read by `verify_repository` at all. A
  user was left with *"repository verification found at least one failed object, block, or ref; see
  item outcomes above"* and nothing above that actually said so.
- **`verify` now prints each failed received ref by name**, alongside its existing pointer line, with
  the same real message the check itself raised — for example: `received ref remotes/heads/main:
  failed: object type mismatch: expected block, got blob`. A received ref that is merely not yet
  trusted (its own signing key not adopted) is unaffected by this fix and continues to surface only
  through the existing publication-trust reporting, never duplicated under this new line.

### Fixed — `archive export` of a repository that accepted a sync artifact or deleted an edited text file wrote a file its own `archive verify`/`archive import` refused

- **0.51.0's archive closure check required every stored object's own reference to resolve inside
  the archive, more strictly than the store's own `prikk verify` ever does.** For anyone who used
  `archive export` as a backup path on a repository that had run `sync accept` (a `RecognitionClaim`
  naming a block, and the patches sealed into it, from another repository — the normal way work
  arrives, before the claim is sealed locally) or on a repository where a text file was edited,
  sealed, and later deleted (the sealed `Patch`'s own deletion preimage names a Blob the repository
  never stored, DC-65): the export itself always succeeded, but that same archive's own
  `archive verify` then failed with *"… references `<id>`, which this archive does not carry"*, and
  `archive import` refused outright — even though the source repository's own `prikk verify` passed
  cleanly throughout. Both failures were fail-closed (nothing written, source untouched), but a user
  who exported without separately running `archive verify` held a file that would not import.
- **The archive's own closure pass now follows exactly the store's own existence rules**, shared
  with the store, not re-derived: a reference the store requires to resolve is still damage if
  missing; a reference the store deliberately never checks (an accepted-but-unsealed claim's own
  block and patch references; a sealed patch's own deletion preimage; a RefState's previous link,
  beyond the one link `verify` checks for a received ref's current state) is not damage in the
  archive either.
- **The archive now also checks the carried ref log, and each local ref against its log, the way
  the store does, with typed targets** — in 0.51.0 these were not checked at all, so an archive
  whose refs disagreed with their own log passed `archive verify` regardless. It now fails, as the
  source repository's own `prikk verify` already does over the identical state. A source caught in
  a half-finished ref publication fails its own `verify` too, and `prikk ref complete` is the way
  out there, same as it always was.
- **A 0.51.0-written archive of either shape now imports cleanly under this fix**, provided its own
  source repository's `prikk verify` passed — checked for real: an archive written by the published
  `0.51.0` binary, of both the sync-accept (unsealed claim) and the edited-then-deleted shapes, was
  verified and imported by the fixed binary without modification.

### Fixed — `archive export` and `bundle export` wrote a file their own import or verify refused

- **An object over the per-object bound (`DEFAULT_BUNDLE_MAX_OBJECT_BYTES`) used to export
  successfully, and only `archive verify`/`archive import` (or a bundle's own `import`) refused it
  afterward** (external review 023). Both `archive export` and `bundle export` now scan every
  object before writing anything and refuse up front, naming the bound, the same one `import`
  already enforces — nothing is written at the destination path, and no temporary file is left
  behind. **A repository holding any such object now cannot be archived or bundled at all**, where
  before it could (incorrectly) be exported and would only fail later, at import.

### Fixed — `show` on a sealed block resolved every patch's node-addressed path against the block's end, not that patch's own state

- **In a block of two or more patches, an earlier patch's own `EditText`/`ChangePerm`/`ReplaceBinary`
  path could render differently after `seal` than it did while queued** (stikk 020): `show` resolved
  every patch in a sealed block against that block's *end* state, so a later patch's own rename or
  delete of the same node changed what an *earlier* patch's path reported — a later rename made an
  earlier edit show the new name, a name that patch never touched under, and a later delete turned an
  earlier edit's own path into `unresolved_node_id`, removing a path the store had given it. Both our
  guide and `show.rs`'s own comment said a patch renders identically before and after `seal`; this was
  the one shape where it did not. Shipped since 0.47.0.
- **Each patch in a sealed block now resolves against its own state** — the block's starting state
  (its parent's, or empty for the first block in a ref's history) folded with the block's own patches
  in canonical order up to and including that patch — using the same per-operation fold
  (`apply_state_effect`) the queued form and every sealed replay already use, so "identical before
  and after `seal`" now holds by construction. The still-genuinely-unresolvable shape is unchanged:
  one patch whose own operations both edit and delete the same node.

### Changed — `archive export` refuses a source caught in a blocking ref-publication state, up front

- **A source repository whose own `prikk verify` already blocks on a ref's pointer-versus-log state
  (`PRIKK-VERIFY-REF-POINTER-LEADS-LOG`, `PRIKK-VERIFY-REF-DIVERGENCE`) used to export successfully,
  and only that archive's own `archive verify` refused it afterward** (0.52.0 step 0's own C1 review,
  N2). `archive export` now shares the store's own fully-reclassified result and refuses up front,
  naming each ref's own remedy exactly as `prikk verify` would — `prikk ref complete <ref>` when the
  store's own rule says the lead is completable, or the store's own divergence message otherwise, so
  the refusal never sends anyone to a command that would just refuse.

### Changed — breaking once: `prikk trust maintainer check` exits `1` for "not trusted" (was `0`)

- **RFC 138 §7.2's original ruling made `check` exit `0` whichever way the question resolved**,
  since a negative answer is a successful query, not an operational failure. That was the riskier
  choice: `check && …` proceeded even for an untrusted key, a misreading that fails open on a trust
  question. **Amended, owner-accepted:**
  `check` now exits `0` only when the key is trusted, and `1` when it is not — the same code an
  unreadable policy already used, since both mean "do not proceed," so the shared code now fails
  closed instead. `2` is unchanged (a missing or malformed `--key-id`). The exit still does not
  travel as an error: the answer prints on stdout exactly as before, and there is no `error:` line
  for "not trusted" — only a genuinely unreadable policy still reports one. A caller that must tell
  the two apart reads `--format json`: an answer object with `"trusted": false`, or no answer object
  at all.

## 0.51.0 — 2026-10-13

### Upgrading

- **Rust callers of `prikk-store`:** this release adds `export_archive`, `verify_archive`,
  `import_archive`, and `cancel_import`, with new report/enum types
  (`ArchiveExportReport`, `ArchiveSectionKind`, `ArchiveVerifyReport`, `CarriedMaintainerKeySummary`,
  `ArchiveImportReport`, `ArchiveImportOptions`, `LandingOrigin`, `LandingOutcome`,
  `PlannedRefLanding`, `CancelImportStep`, `CancelImportReport`), plus `compact`'s own
  `KeepSlotReport`. Every one of these is `#[non_exhaustive]`, so this compiles unchanged if
  constructed and matched only through the crate, per the existing convention — construct with
  `..` or the type's own `Default`, match with `..`.
- **Rust callers of `prikk-error`:** a new public variant, `PrikkError::CountOverBound`, for a
  DC-86 bound on a count (entries, sections, records) rather than a byte length — it carries its
  own `declared_what`/`unit` fields so its message names its own subject.

### Output changes

- **Every ordinary repository writer** (`commit`, `seal`, `branch`, `trust maintainer add`,
  `bundle import`, `compact`, and the rest) **can now refuse with a new message** while an
  `archive import` is mid-flight or was interrupted: *"an archive import did not finish (id …);
  every repository writer refuses while its journal is present — run the same import again (it
  resumes), or `prikk doctor --cancel-import <id>`"*. `prikk doctor` gains a new issue,
  `PRIKK-DOCTOR-INTERRUPTED-IMPORT`, naming the same two ways out — and, if a real kill (not a
  command that returned its own error) left a lock file behind that does not appear to belong to a
  running process, `prikk unlock` first, ahead of either.
- The ambiguous generation-log refusal, and `PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS`, now name
  `prikk compact --received-index|--trust-policy --keep-slot a|b --plan-only` first, before the
  whole-`.prikk/` backup.
- `prikk doctor --recovery-list` printed every entry as "cut at N M bytes", including a whole-file
  replacement (`--keep-slot`'s own save, and the commit witness/`ref-name` rewrite), which read as
  a truncation even when nothing was removed from the end. A `Replace` entry now prints "replaced,
  N bytes saved" instead; a `Cut` entry is unchanged.
- `seal`, `tag create`, `branch create`, and `branch close`, over a ref left mid-publication by an
  earlier crash, named `` `prikk doctor --repair-tails` `` first (because the tail guard ran
  first). They now name `` `prikk ref complete <ref>` `` directly, the one step that actually
  finishes it.
- `prikk verify`'s *"trailing partial WAL bytes"* count, and the *"warning: active WAL contains an
  incomplete trailing record"* line, no longer count a record the commit witness already
  acknowledges as damaged or lost (before: the identical bytes were counted and warned on twice,
  once as acknowledged damage and once as an ordinary tail — `--repair-wal-tail` would have
  truncated the very record `--discard-damaged-commits` exists to handle formally).
- `PRIKK-DOCTOR-VERIFY-OK` (*"repository structural verification scan completed"*) is now decided
  last, over every issue a `doctor` run raises, and is absent whenever any stage failed or any
  error-severity issue was raised (before: it printed unconditionally, sometimes beside the very
  errors it seemed to clear).
- `prikk compact --pointer-index`, refusing to act on a deduced (not decided) live slot, printed
  `` `integrity error: …` `` (nothing is damaged). It now prints `` `precondition not met: …` ``.
- New warning, `PRIKK-DOCTOR-RETIRED-SLOT-TAIL`: a compaction cut short can leave a torn tail on a
  container's own *retired* (non-live) slot — not at risk, since the live slot and the generation
  log are both sound, but previously invisible until the next compaction silently overwrote it.
  Named by `prikk verify` and `prikk doctor`, with no action required: the next ordinary
  `prikk compact --pointer-index|--received-index|--trust-policy` run overwrites it.
- `prikk verify`'s appended-file tail listing no longer reports an *"interior damage"* line for a
  container whose generation log is merely ambiguous (before: the identical state printed both
  `PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS` and a separate, misleading interior-damage line — nothing
  there failed to decode; the log simply names no live slot).

### Fixed — a ref-log tail, an acknowledged-damage WAL record, a deduced pointer-index state, and an ambiguous generation log were each reported in a way that pointed at the wrong command, or twice

- Six reporting corrections from external reviews 020 and 021, all local conditions — none
  reachable by a received bundle, an exchange artifact, or a peer's objects: a ref-log tail left
  by an interrupted publication now names `ref complete` directly instead of `--repair-tails`
  first; an acknowledged-damage WAL record is no longer double-counted and double-warned as an
  ordinary tail; `PRIKK-DOCTOR-VERIFY-OK` is now decided last and absent beside any error, instead
  of printing unconditionally; `` `compact --pointer-index` `` on a deduced slot refuses with
  `precondition not met:`, not `integrity error:`; a compaction's own retired-slot tail is now
  named, where before it was silently invisible; and an ambiguous generation log no longer also
  reads as interior damage in `verify`'s own tail listing. See Output changes, above, for each
  one's exact before and after.

### Added — `prikk archive export|verify|import [--adopt] <file> [--format json]`, and `prikk doctor --cancel-import`: a whole repository, verbatim, in and out of one file

- **RFC 155.** A new `PREPO001` file format carries every object container, the ref log, the
  resolved content of the ref pointer index, the received index, and the trust policy, plus the
  adopted maintainer keys and the author key material — the backup and transfer story `bundle`
  (one ref) never covered.
- **`archive export <file>`** streams the whole repository into one file, memory bounded
  independently of repository size (measured flat at the release-gate node counts and at 1 GiB of
  blob content). Holds every container lock for the whole run, so an export taken during a
  concurrent `seal` is the repository strictly before or after it, never a mix. Refuses before
  writing anything if an active session holds queued, unsealed commits (naming `prikk seal`), or a
  slotted container's generation log cannot be resolved (the existing `doctor`/`verify` texts). Its
  report names sound object counts by type and ref counts by namespace (local branches, tags,
  received) — the same things a user can check against `branch list`.
- **`archive verify <file>`** is a streaming, read-only reader needing no repository. It finds the
  manifest by seeking to the fixed end trailer, never scanning, and checksums the manifest itself
  before trusting any field inside it (including the declared repository format, which must be one
  this build knows how to read). It checks reference closure in two passes with an id set (memory
  bounded by object count, never by archive bytes), and every signature against the archive's own
  carried author and maintainer material, through the same checks a local repository's own
  `verify` already uses. A signature by a key the archive simply does not carry is named *"not
  checked"* and does not make the archive inconsistent — trust is always the receiver's own
  decision (`trust maintainer add`), never the archive's own carried record; a signature by a key
  the archive **does** carry, that nonetheless fails to verify, is damage (this catches only a
  tamperer who leaves the key in place — the receiving repository's own `verify`, after import, is
  the real check). The report always shows both counts together, *"signatures checked: N, not
  checked: M"* in text and `--format json` — even an archive whose carried key section is stripped
  or swapped, reading every signature as *"not checked,"* says so plainly rather than looking
  identical to one that checked everything. Each object-container section's own frames are
  classified exactly as a live repository's own container read already classifies the identical
  bytes: a complete frame that fails its own checksum is damage, named by section and offset; an
  incomplete frame (a crash tail, or one a later write overran) is named as an interrupted append,
  never with damage-shaped wording, and never refused on, so a backup of a repository whose own
  `verify` exits 0 still restores. Each
  section's own trailing checksum must also equal what the manifest itself recorded for it, or
  that too is damage. It reports *internally consistent*, **never** *trusted* — the note saying so
  prints only when the archive genuinely is consistent, never beside a damage line or an error
  exit — and lists the archive's own carried maintainer keys labeled *"carried, not adopted."*
  Writes nothing, on any exit path.
- **`archive import <file> [--adopt]`** is strict: untouched, or complete. The journal — the
  archive's own identity, every appendable container's starting length, and the landing plan — is
  the first write, and every container lock it names (the object store, the ref pointer index, the
  ref log, the received index) is held structurally from the journal to the commit point, which
  empties the journal (keeping its name). Stage 1 writes objects one at a time, never the whole
  archive or even one whole object type in memory together (peak RSS bounded by about five times
  the single largest object the archive carries, independent of the archive's own total size — up
  to about 1.3 GiB under the existing 256 MiB per-object ceiling), admitting a carried signature for
  an id already held through RFC 156 §4's merge (the same path `bundle import` uses) — a signature
  that does not qualify is dropped and named, never silently discarded. Stage 2 records carried
  author keys. Stage 3 lands every ref the archive carries, once each, idempotently: the archive's
  own received pointers land under their own, already-`remotes/`-shaped name; its local refs land
  under `remotes/<ref>` by default, or as a real local branch under `--adopt`, when — and only
  when — it is absent locally, every step of its own history (replayed from genesis, not only the
  tip) is signed by a key this repository has adopted and verifies, and its compare-and-swap
  against *absent* holds; every other ref still lands under `remotes/`, with the reason named. On a
  name collision between the exporter's own local ref and one of its own carried received pointers,
  the exporter's own ref always wins the name; the colliding received pointer is not landed, and is
  named in the report instead (its own objects are still imported regardless). A plain import
  (without `--adopt`, or where it could not apply) names every planned entry — landed or not —
  whose own tip carries no maintainer signature this destination repository already trusts yet,
  by its own signing key id, since a subsequent `prikk verify` will fail their publication trust
  until `trust maintainer add` adopts it (or the import is re-run with `--adopt` once it is) — the
  `--adopt` hint is offered only when one of those named entries is the exporter's own ref, since a
  received pointer can never be adopted. Re-importing the same archive reports *already imported*.
  A real kill is recoverable: `prikk doctor` names the interruption and both ways out (see Output
  changes above for the exact sequence).
- **`prikk doctor --cancel-import <id> [--plan-only]`**: for every container the journal names,
  saves the bytes past its journaled starting length to the recovery log, then truncates back;
  refuses an id that does not match the journal present. `--plan-only` previews without writing.
- See [the commands reference](docs/src/reference/commands.md), [the archive format
  reference](docs/src/reference/archive-format.md), and [the backup/restore
  guide](docs/src/guide/backup-restore.md).

### Added — `prikk compact --received-index|--trust-policy --keep-slot a|b` lets the user choose a slot when the generation log is lost

- For the received index and the trust policy container, a lost generation log can leave two slots
  that fit two equally honest histories — proven, not merely undecided (handoff 165's own H1/H2
  twin). Until now the only way out was a whole-`.prikk/` backup. `--keep-slot a|b [--plan-only]`
  prints each slot's own entry count and folded state (for the trust policy, the keys trusted in
  one slot and not the other, by name) and which slot content would deduce, or that the state is
  ambiguous; unless `--plan-only`, it then treats the chosen slot as live and compacts it into the
  other slot, saving what it overwrites — the slot and the generation log, as one recovery run,
  before writing anything, the identical save-before-write order an ordinary deduced compaction
  already uses. Refuses when the generation log already names a live slot (plain `compact` is for
  that), when the chosen slot does not decode cleanly or holds no entries, with `--pointer-index`
  (its own rebuild never reads either slot as live, so there is no choice to make), or with `--all`
  or more than one target (it names which slot of exactly one container). A real run also names the
  recovery run's own id, to restore by.

## 0.50.0 — 2026-10-09

### Upgrading

- A repository found with a lost generation log is now read correctly when content decides it, and
  `verify`/`doctor` warn rather than stay silent about it. For the received index and the trust
  policy container, running the exact `prikk compact` command the warning names records the slot
  and ends the warning; that same run also saves the slot it is about to overwrite, before writing
  anything, so it is byte-identically restorable until a later write. For the ref pointer index,
  `compact --pointer-index` instead refuses in this state, and the warning names `prikk doctor
  --rebuild-pointer-index --plan-only`, then the rebuild, which needs no such save at all.
- A lost generation log beside a re-imported older received tip, or beside a key revoked and
  re-trusted, now refuses rather than guess: two equally honest histories can leave byte-identical
  slot files with opposite answers, and no rule that reads only the slots can be right in both.
- Library users: `GenerationLogDeductionNote`, `AppendedFileTailStatus`, `ContainerInteriorDamage`,
  and `ContainerGenerationAmbiguity` are now exported from `prikk-store`'s own crate root; all four
  are `#[non_exhaustive]`. `prikk_error::PrikkError` gained a new variant, `AmbiguousGenerationLog`
  (the enum is itself `#[non_exhaustive]`, so this is additive, not breaking, for any exhaustive
  match — none exists in this workspace).

### Output changes

- `verify`: a new warning when the current-branch pointer exists but cannot be resolved.
- `verify`: a new informational line, ``current-branch: not set; commands without `--ref` use
  heads/main``, when the pointer file is simply absent. Every repository initialized before 0.42.0
  now prints it.
- `verify` on a torn object-index tail: now a warning, exit `0` — 0.49.0 exited `1`.
- `verify`/`doctor`: the WAL-trailing-partial warning no longer appears when the commit witness
  already explains those identical bytes as acknowledged damage or loss.
- `verify`: "a record before the last acknowledged one does not match" now names the still-sound
  sequence it compares against and states plainly that this is not a crash shape; "acknowledged
  commits: none recorded" now adds "(the classification of a session written before 0.49.0
  applies)".
- `verify`/`doctor`: a new warning when a compacting container's generation log names no live slot
  but content decides it, naming the container and the deduced slot. For the received index and the
  trust policy container, it names the exact `prikk compact` command to end it, which now also says
  it saves the other slot, and the generation log, first. For the ref pointer index, `compact
  --pointer-index` refuses in this state instead, so the warning names `prikk doctor
  --rebuild-pointer-index --plan-only`, then the rebuild.
- `doctor --recovery-restore`: when the entry names a ref-pointer-index meaning file and the
  pointer index's own generation log names no live slot, the refusal now names the rebuild —
  it used to name `prikk compact --pointer-index`, which refuses in this exact state too.
- `verify`/`doctor`: a new, distinctly typed error when a compacting container's generation log is
  lost and the two slots genuinely disagree (not damage) — naming a whole-`.prikk/` backup, or, for
  the ref pointer index, the rebuild.
- `doctor`: `PRIKK-TRUST-POLICY-INVALID`'s own recommendation, when the trust policy container's
  state is the cause, now names `PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS` or `-TRUST-POLICY-INTERIOR-
  DAMAGE` instead of "configure trusted MAINTAINER keys," which does nothing to end either state.
- `commit`, `seal`, `tag create`, `branch create`, `branch close`, `merge`, `doctor
  --repair-tails`: a genuine one-transition lead's refusal now names `prikk ref complete <ref>`,
  where it previously gave the same generic refusal every other incomplete-publication reason still
  gives.
- `doctor --repair-tails`: a damaged pointer-index entry's refusal now names `prikk doctor
  --rebuild-pointer-index`.
- `doctor --rebuild-pointer-index`: now refuses, rather than silently dropping or abandoning, a
  deep, fully-signed lead and a torn pointer-index tail; a real run that changes nothing now prints
  "pointer index already matches the log; nothing written" in place of "pointer index rebuilt".
- `doctor --repair-tails --plan-only`: new flag. Prints `<file>: would truncate N trailing byte(s)`
  for each file it would repair. No "before": the flag itself is new in 0.50.0.
- `bundle import`: a new refusal when a carried or locally-held attestation's own target block is
  absent, before any write.
- `verify`/`doctor`: a complete, corrupted record in the ref pointer index now names `prikk doctor
  --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`, directly, in
  place of the same generic failure text that sent the user back to `doctor`.
- `verify`/`doctor`: the identical shape in the received index or the trust policy container now
  says plainly that no repair exists, naming a copy of the whole `.prikk/` directory from a backup
  as the way out (the trust policy text also says to re-apply every trust change made since that
  backup), in place of the same circular text.
- `doctor`: a `PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE` error caused by one of these three containers'
  own damage now names that damage issue's own code instead of the generic "inspect the failing
  stage," and that damage issue now prints first, before the current-branch warning and these
  stage errors.
- `verify`/`doctor`: the current-branch warning no longer recommends `prikk branch switch` when the
  real cause is one of those three containers' own damage.

**No JSON output changes.** `verify --format json` prints the same fields as before; `doctor` and
`bundle import` have no JSON output at all.

### Fixed — an emptied or removed generation log read the wrong slot: a removed maintainer key could read as trusted again, and a new branch could disappear from `branch list`

**The consequence, in plain words:** any of the three compacting containers' generation logs — a small file
recording which of two slots is currently authoritative — reading as empty or absent after a compaction had
genuinely switched the live slot once made every reader fall back to the original slot, silently, as if
nothing had ever compacted. For the ref pointer index this could make `branch list` (and, through the same
resolver, `status`, `commit`'s default `--ref` resolution, and `tag list`) omit a branch written only after
the switch, with no warning and exit `0`. For the trust policy container, the same shape could make a
removed maintainer key read as trusted again — a policy from before a revocation, served silently. `verify`
caught a *symptom* of the pointer-index case through an unrelated cross-check (a ref-log/pointer divergence);
nothing caught the trust-policy case at all.

**Raised by the external review of the 0.49.0 candidate** (019 §5.7: which slot is read once a
generation log is emptied?), **and reproduced by the architect:** seal, compact the pointer index,
create a branch (landing only in the now-live slot), then empty the generation log. `branch list`
printed the first branch only, exit 0. **The fix's own first version was itself found wrong by a
second external review of the 0.50.0 candidate** (020 §3.1): after an even number of compactions,
the one-directional test it used could still answer with a stale, superseded slot. Corrected, and
proven exhaustively by command-built cases rather than reasoned about in the abstract (the case table
behind the first fix covered only one parity).

**Affected since the compactor first shipped: 0.20.0** (`e82bd8b6`, "RFC 102 Stage 6 Step 2 round 3 — the
compactor, and route writers through the resolver"; the generation-log mechanism itself, `b33d1942`, same
day). Not measured against historical released binaries directly — confirmed from source and from a
reproduction against the current tree, the same evidentiary footing this project has used before for a
defect whose triggering code is unchanged since 0.20.0. No advisory (disclosure only). **Action: upgrade;**
every reader and writer of the three containers now deduces the live slot from its own content in this
exact state when content can decide it, and refuses, distinctly from damage, when it genuinely cannot.

Fixed in this release: `resolve_live_slot`/`resolve_live_slot_with_tail`
(`foundation/generation.rs`) now **deduce** the live slot from the two slots' own entries when the
generation log names no live slot but the non-default slot holds data. The first version of this fix
tested only one direction — whether the non-default slot is derived from the default one — and an
external review of the candidate (020 §3.1) found that after an *even* number of compactions, where
the default slot is actually the newer one, a superseded entry left in the non-default slot could
defeat that one-directional test and answer with the stale slot anyway, losing every write made
since (for the trust policy container, this could read a revoked key as trusted again). The corrected
rule tests **both** directions — whether either slot is a compaction of some earlier point in the
other's own history, or the other took real writes after a full compaction of it — and decides from
whichever direction holds. When both hold and the two slots fold to the same entries, either reading
is correct. **When neither direction holds, or both hold and the slots disagree, the state is
genuinely ambiguous, not merely undecided — proven, not assumed:** two equally honest command
histories (add a key, compact, remove it; or compact again, then add the key back) can leave
byte-identical slot files with opposite answers on whether that key is trusted, so no rule that reads
only the slots can be right in both. This now refuses with its own distinct, typed error
(`PrikkError::AmbiguousGenerationLog`, never confused with a damaged record), naming the way out:
restoring this repository's whole `.prikk/` directory from a backup taken before the generation log
was lost (the trust policy text also says to re-apply every trust change made since), or, for the ref
pointer index specifically, `prikk doctor --rebuild-pointer-index`, which never reads either slot in
the first place. `prikk verify` and `prikk doctor` now warn when the state is merely deduced (not
ambiguous) — naming the container, the deduced slot, and the exact command to end it. For the
received index and the trust policy container, that command is `prikk compact --received-index`/
`--trust-policy`, and it now **saves the slot it is about to overwrite, and the generation log, as
one recovery run first, before writing either** (a slot's own meaning file, for these two
containers, is its generation log — saving the slot first, while the log still holds its own
before bytes, and computing the log's own after-bytes without yet writing them, keeps a crash
between the saves and the real writes from losing anything: the run is already durable by then),
restorable byte-identically by `prikk doctor --recovery-restore` until a later write touches either
file. **For the ref pointer index, `compact --pointer-index` instead refuses outright in the
deduced state**, naming the rebuild: the rebuild already saves correctly (re-deriving from the ref
log, reading neither slot as live), so there is nothing a compaction's own save would protect that
the rebuild does not already handle, and naming one way out avoids a second, narrower path. A
restore from the recovery log is the one exception to the silent deduction, for every container:
it is a deliberate writer, so it refuses outright when a meaning file's own container is in the
ambiguous *or* deduced state, rather than risk comparing against a meaning file that is itself
stale.

### Fixed — a pointer-index rebuild had two ways to lose data silently: a deep, signed lead dropped, and a torn pointer-index slot abandoned unsaved

**The consequence, in plain words:** `prikk doctor --rebuild-pointer-index` treated any pointer more
than one transition ahead of the ref log the same as an unrelated or damaged one, and dropped it —
even when every `RefState` in the chain was signed by a trusted key and each one chained back,
transition by transition, to the ref log's own tip. A run of several already-authorized publications,
left pending behind whatever made the rebuild necessary, could be discarded in a single rebuild, not
only the first of them. Separately, the rebuild refused on a torn tail in the ref log and in the
generation log before touching anything, but not on one in the pointer index itself — the one file of
the three it reads that this up-front refusal did not cover — so a torn pointer-index slot was
silently abandoned, unsaved, while the rebuild proceeded and exited `0`. Found by review 019 (§2.2,
§4.4): the most severe shape of the first defect is a ref log emptied outright. On 0.49.0, every way
out *succeeded* — `ref complete`, then `--rebuild-pointer-index` — but
the rebuild re-derived the pointers from the now-empty log and silently dropped every published
state; reads afterward answered as if nothing had ever been published, while `verify` exited `0`.

**Found by the external architect's own review** (019 §5.1 and §5.4, RFC 165 R5 amendment). **Affected
since `--rebuild-pointer-index` first shipped: 0.49.0** (`09b41895`). No advisory (disclosure only — the
rebuild is a local, operator-run command, not reachable by a peer's bundle or an exchange artifact).
**Action: upgrade;** a rebuild that finds either shape now refuses instead of proceeding over it.

Fixed in this release: before dropping a pointer `evaluate_known_
lead` does not recognize, the rebuild walks the whole candidate chain read-only, requiring every
`RefState` in it to verify against the trust policy, chain to the next by exactly one transition, and
reach the ref log's own tip. Only a chain that fails one of those checks (broken, forked, or unsigned)
is still dropped as before; a chain that passes refuses the rebuild, naming every affected ref and how
many transitions deep its chain runs, and recommends restoring the ref log from a copy before trying
again. The pointer index's own trailing-partial bytes are now checked the same way the ref log and
generation log already were, before anything else runs, with the same wording and way out
(`prikk doctor --repair-tails`, then retry). A real run also no longer claims `"pointer index
rebuilt"` when nothing actually changed — every ref's `before` already equalling its `after` now
prints `"pointer index already matches the log; nothing written"` instead, and writes neither a new
slot nor a new generation record for a no-op.

### Fixed — a damaged ref pointer index, received index, or trust policy record sent the user in a circle, and the current-branch warning recommended the wrong fix

**The consequence, in plain words:** a complete, corrupted record in any of these three containers
(never a tail — those are already covered) made every `verify`/`doctor` stage that reads the
container fail with "ref pointer index has a damaged entry; run doctor before reading" — but running
`doctor` reads the identical container the identical way, so it answered with the same failure again,
naming no way out. Separately, when the same damage also broke `current-branch` resolution, `verify`
and `doctor` both recommended `prikk branch switch`, which does nothing: the pointer file itself was
fine, and nothing about this damage is a bad branch name.

**Found while reading what `doctor` prints for a complete damaged pointer-index record, following up
on review 019's own grading of the rebuild's way out** (019 §2.2, §4.4; the pointer-index rebuild
itself only gained its way-out routing for the deep-lead and torn-tail shapes above — this round
found the plain interior-damage shape still untouched). No advisory (disclosure only — a local
diagnostics gap, not reachable by untrusted input, and never a false pass: every one of these
failures already correctly refused; only the recommendation was unhelpful or wrong).

**Action: upgrade.** For the ref pointer index, `verify` and `doctor` now name `prikk doctor
--rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`, directly, instead
of sending the user back to `doctor`; running it clears the damage, since the rebuild re-derives the
index from the ref log rather than reading the damaged slot. For the received index and the trust
policy container, no repair exists for interior damage (neither is re-derivable from anything else
this repository holds) — `verify` and `doctor` now say so plainly, naming a copy of the whole
`.prikk/` directory from a backup taken before the damage as the way out (never a single file: the
two slots and the generation log are one set, and restoring the slots alone could leave a log naming
a slot the restored copy disagrees with — for the trust policy container specifically, an older copy
could re-trust a key revoked since, so the message also says to re-apply every trust change made
since that backup). `doctor`'s own generic "a verification stage is incomplete" error, which the
identical damage also causes (as many as five at once, for the pointer index: `Objects`, `Refs`,
`LocalTagTrust` directly, `RefUpdateSchemaTrust` and `PublicationReclassification` blocked by `Refs`),
now names the one dedicated issue that explains it instead of the bare "inspect the failing stage" —
and that dedicated issue prints first, before the current-branch warning and these stage errors, so
the one message that names the real way out is the first thing printed, not the last of several that
used to disagree. The current-branch warning, in both `verify` and `doctor`, no longer recommends
`branch switch` when the real cause is one of these three containers' own damage — decided by the
same direct, independent check that drives the dedicated issues above, never by matching the error's
own text.

### Fixed — a torn object-index tail with no decode failure could make a sound, just-written object read as missing, failing `verify`'s ref-publication scan

**The consequence, in plain words:** after an ordinary crash that left the object index's own trailing
bytes torn (not corrupt — simply incomplete, the normal shape of a crash mid-append), the most
recently written object's own index entry is exactly the one the torn tail omits. A reader that
checked only for a decode failure, not for a trailing-partial tail, read that object as missing even
though its underlying container record was fully sound — `verify`'s own ref-publication scan, built on
this same lookup, could fail a stage over an object that was never actually lost.

**Found by the architect's own review.** **Affected since the object index became
a non-refusing cache: 0.48.0** (RFC 162 rules 1-2, `9bff75e4`). No advisory (disclosure only — a false
failure, never a false pass; an ordinary crash recovery path, not reachable by untrusted input).
**Action: upgrade;** a trailing-partial tail now takes the identical in-memory container rescan the
damaged case already did, instead of a narrower fallback that never saw the torn entry.

Fixed in this release: `object_store.rs`'s `resolve_object_location` and `IndexSnapshot::open` both
fall back to `rebuild_index_from_containers` on a trailing-partial tail, not only on a decode failure;
`IndexSnapshot::open`'s own `known_length` keeps the sound prefix's extent in the tail case rather than
the raw file size, so a write that follows rebuilds the on-disk index first instead of appending behind
an index that looks already caught up.

### Added — `doctor --repair-tails` gains `--plan-only`, more specific guidance at a publication-blocked refusal, and three new or clarified lines from `verify` and `doctor`

**One new flag:** `doctor --repair-tails` now accepts `--plan-only`, previewing every file it would
truncate without writing anything — as `--rebuild-pointer-index`, `--discard-damaged-commits`,
`--restore-queue-target` and the recovery verbs already do.

**Otherwise no new flags or commands**, only more specific text:

- `commit`, `seal`, `tag create`, `branch create`, `branch close`, `merge`, and `doctor
  --repair-tails` each refuse exactly as before when another ref's publication is left incomplete,
  but when that refusal is a genuine, one-transition lead — the case `prikk ref complete <ref>`
  resolves — the message now says so and names the command, instead of the same generic refusal
  every other incomplete-publication reason still gives.
- `doctor --repair-tails` now names `prikk doctor --rebuild-pointer-index` as the way out when the
  pointer index itself has a damaged entry, rather than stopping at "this repair does not modify it."
- `prikk verify` gains a warning when the current-branch pointer exists but cannot be resolved
  (mirroring `doctor`'s own `PRIKK-DOCTOR-CURRENT-BRANCH` recommendation, so the two reports never
  disagree about what to do next).
- `prikk verify` gains an informational line — ``current-branch: not set; commands without `--ref`
  use heads/main`` — when the pointer file is simply absent (true of every repository initialized
  before 0.42.0, a normal, unaffected state).
- `verify`'s own "active WAL contains an incomplete trailing record" warning is now suppressed when
  the commit witness already explains those identical bytes as acknowledged damage or loss
  (`doctor`'s matching issue is suppressed the same way) — recommending `--repair-wal-tail` there was
  a dead end, since that record is exactly the one `--discard-damaged-commits` exists to handle
  formally.
- `verify`'s "a record before the last acknowledged one does not match" error now names the
  still-sound sequence it compares against and says plainly that this is not a crash shape and no
  repair rewrites possibly-tampered history.
- `verify`'s "acknowledged commits: none recorded" line now adds "(the classification of a session
  written before 0.49.0 applies)", so silence is not mistaken for nothing having been checked.

### Added — `prikk doctor --rebuild-pointer-index` now has a way back

Before a real run flips away from the live slot, it saves a full copy of it, the rebuilt slot's own
pre-rebuild bytes, and the generation log's own before/after bytes — to the recovery log, under one
run. `prikk doctor --recovery-restore <id>` undoes the whole switch byte for byte: all three files go
back to exactly what they were, naming the old slot live again. A restore refuses outright, and
writes nothing, if anything has since changed what it would overwrite — most notably, an ordinary
write landing in the rebuilt slot (a new branch, a publication): its own saved hash, checked fresh at
restore time, is what catches that, so a restore can never silently drop work done after the rebuild.

### Added — an Attestation's own `target_block_id` is now checked too

`prikk-object` gains `AttestationPayload::decode_canonical` — a previously missing decoder, which kept
this one field unchecked even though `verify` already required the
attestation object itself to be present. No format change: this reads the same wire bytes
`AttestationPayload`'s own `encode_canonical` has always written. `verify` now decodes each required
attestation and requires its own `target_block_id` to be present as a Block too, naming the
attestation and the missing block; `bundle import` carries the identical check before any write, so
an attestation that arrives without its own target (whether the target is missing entirely, or simply
not carried by the same bundle) refuses the import rather than leave a gap `verify` would otherwise
find later. No producer in this repository writes a non-empty `required_attestation_ids` today, so
this is a defensive closing of the gap, not a change an honest repository can observe.

## 0.49.0 — 2026-10-07

### Security

- **Resynchronising over crafted content was quadratic in 0.48.0 (RFC 167, M5).** Upgrade. No advisory.
  The WAL, object containers, trust policy, the received index, the ref log container and the pointer index share
  one scan that, on meeting a torn or invalid frame, checks the rest of the file for a sound frame hidden behind
  it. A file packed with fake frame headers, each claiming a body reaching exactly to the end of the file, made
  that scan quadratic: `verify` over a 2 MiB hostile WAL tail took 13.98 s (0.24 s at 256 KiB), extrapolating to
  hours at 64 MiB; a received blob's bytes sit inside sound frames, so this was reachable from outside the
  repository through `bundle import`/`sync accept` given one torn or damaged frame earlier in the same container.
  **Affected: 0.48.0 only** (the quadratic path first shipped there). Each of the six readers now carries a work budget (bytes
  hashed, at most 8x the input) shared across every candidate the scan visits; a scan the budget cuts short is
  always damage, never a tail — never silently accepted, whatever the cost. Measured at 64 MiB: 0.25–0.29 s on
  both hostile shapes, every affected reader. A second, independent decode of the same WAL that `verify` had
  picked up since 0.49.0's own earlier rounds (RFC 164 Rule E's reachability walk, re-decoding `default`'s WAL a
  second time) is also removed: honest `verify` cost is unchanged from 0.48.0.

- **`bundle import` accepted a received ref whose earlier states or required attestations were not carried (0.20.0–0.48.0).** It now refuses such a bundle, and `verify` reports a received tip whose previous state is missing. Run `prikk verify` to find any ref imported before this release. No advisory.
  An imported bundle's exported ref must carry, or already have, every earlier RefState on its chain
  (`previous_ref_state_id`) and every attestation its RefStates require. Before this, the import checked the
  exported target, blobs, parents and manifests, but not these, so a bundle with a cut chain imported a received
  ref whose history was missing. Honest exports are unaffected: `bundle export` already carries the whole chain
  and every required attestation. The refusal happens before any write, the same as the other closure checks.

### Upgrading

- A repository from 0.48.0 gets `recovery/log` and the session witness at its first write, not when it is opened.
- `recovery/*.bytes` files left by 0.20.0–0.48.0 repairs are listed by `doctor --recovery-list` as the older format. They are
  never restored and never deleted; `doctor --recovery-clear` does not touch them.
- A session whose `ref-name` a crash tore in 0.20.0–0.48.0 is refused by `commit`, `seal` and `rollback-draft`. The way out is
  `prikk doctor --restore-queue-target --ref <ref> [--not-current-branch] [--plan-only]` (RFC 166 §1.6).
- `doctor --repair-tails` covers ten files: the ref log is now one of them.
- The new recovery and witness report types are `#[non_exhaustive]`; a consumer that matches them exhaustively needs a wildcard arm.
- `bundle import` now refuses a bundle whose ref's earlier states are not carried; export it with its full history.

### Output changes

Repair output says `saved to recovery/log, run <id>` in place of `saved to .prikk/recovery/<name>.bytes`. `verify` prints one
line when `recovery/log` has damage: `recovery log: N damaged region; a save there cannot be restored`. Its exit status and its
JSON report are unchanged.

`verify` reads the previous RefState of each received ref's tip and reports
`received RefState <id> names missing previous RefState <id>` as that ref's failed item. This is one read per
received ref, the tip's link only (a received ref has no RefUpdate log to check deeper links against).

An object-container frame whose full claimed body is present and whose checksum fails is now an interrupted append only
when a later, sound frame starts **inside the range its own header claims** -- a torn frame that a later write overran.
Otherwise it is a failed object item, even when later commits follow it. Before this, any checksum failure with bytes
after it was worded as an interrupted append (a tolerated warning), which is what an earlier object's bit rot, followed
by ordinary later commits, looked like. The probe that decides is the same budgeted scan a short read uses; exhaustion
counts as damage. **Also a budget correction:** a candidate's checksum hashes its 18-byte header as well as its body, and
the budget now charges both (a zero-length candidate used to hash 18 bytes for nothing; a claimed-range file measured at
12.5x the input, now 4.9x, under the one-decode bound of 9x).
Every other framed reader (the WAL, trust keys and policy, pointer index, ref container, received index, author keys,
generation files) now charges its candidates' headers too. Their bound held without it, since their sound-frame probe
runs once per decode, so this is accounting, not a measured overshoot; no output changes.

An object container frame whose checksum fails is reported as a failed object item (`verify`/`doctor` exit non-zero
unconditionally) when nothing at all follows its claimed body in the container — previously it was worded and
counted exactly like a crash-torn frame ("interrupted append... a harmless remnant, not damage"), tolerated as a
warning and left for connectivity to judge. RFC 165 R5 (§9.2) already drew this line for the ref log container;
this applies the same rule, narrowed, to object containers: a torn tail is a *prefix* of a frame, and a frame with
nothing physically after it cannot be one. **Known gap, not fixed this round:** a checksum mismatch where later
bytes *do* follow the claimed body is still worded as an interrupted append, even when those bytes turn out to
belong to a later, unrelated frame rather than prove anything about this one — telling the two apart in general
needs the same budgeted "sound frame hiding in the claimed range" scan the torn-tail path already runs, which is
unscheduled.

- `doctor`/`verify`, the WAL: `error [PRIKK-DOCTOR-VERIFY-WAL-RECORD-INCOMPLETE]: WAL record at offset <N>
  failed verification: the bytes after byte offset <N> look like many frame headers` — followed by "stopped
  checking after 8x the file's size and treats this as damage, not a torn tail" — the repair
  `--repair-wal-tail` refuses it (it truncates a torn tail only); run `prikk doctor` for diagnosis.
- The pointer index, trust policy, and the received index report the identical "look like many frame headers
  ... treats this as damage" text at their own offset; the repair
  refuses it (the tail repairs truncate a torn tail only); run `prikk doctor` for diagnosis.
- Object containers and the ref log container report the same text **without** "damage" (their own existing
  wrapper already says "a harmless remnant, not damage" or "not a harmless remnant until repaired" /
  "a damaged record ... the way out is a copy", and the inner text no longer contradicts it — RFC 167's own
  design round found the prototype did, and the review rejected it).

- `prikk verify`/`prikk doctor`: a new stage, `commit-witness` (`--format json`'s own `stages[].stage` value
  `"commit-witness"`), and a new report line, `acknowledged commits: <state>` (`none recorded`, `confirmed through
  sequence N`, `pending (confirmed through <N or "nothing yet">, WAL sound through N)`, `agree with the sound
  prefix; the trailing bytes are an unacknowledged crash tail`, `sequence N is damaged`, `sequence N is no longer
  present in the WAL`, `sequence N does not match the queued commit you were told had succeeded`, `unreadable, and
  the WAL has an unexplained tail that cannot be classified`, `unreadable`, `no durable owner can be confirmed for
  this session`, or `unknown (stage did not evaluate)`).
- `prikk verify`: when the acknowledgment record reads healthy, one further line, `acknowledged commits history:
  agrees` or `disagrees` (D4, row 10) — printed only in that one case.
- `prikk verify --format json`: two new verdict condition ids, `commit-witness-integrity` and
  `commit-witness-substituted-earlier-record`, each with its own `message`, following the existing
  `verify-report-v1` shape (an additive key set, not a schema version bump).
- `prikk doctor`: new codes `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE`, `-ACKNOWLEDGED-LOSS`,
  `-SUBSTITUTED-RECORD`, `-UNKNOWN`, `-DAMAGED` (warning), `-OWNERSHIP-MISSING`, and `-STALE` (info) for the
  default active session, each with an `ACTIVE-SESSION-` counterpart (plus its own `-UNREADABLE`) for a
  non-default one.
- `prikk status`: a new line when the next `commit`/`seal` would refuse on the acknowledgment record
  (`warning: the next commit or seal will refuse: <reason>`), and a new line when a queued commit was durably
  written but not yet confirmed (`note: a queued commit was already written but not confirmed, either because a
  previous command was interrupted after its own durable write or because an older prikk wrote it`) — silent in
  every other case, including a stale (connectivity-confirmed drained) acknowledgment record, which only `doctor`
  notes.
- `commit`'s own "no node-addressed changes to commit" refusal now has a second shape: when the active WAL already
  durably holds the exact commit being retried, the message instead says a queued commit was already written but
  not confirmed (the same two indistinguishable causes `status`'s own new note names).
- The refusal text for rows 4, 5, 7 and 9 (`commit`/`rollback-draft`/`seal`/`status`/`doctor`, and each of their
  `PRIKK-DOCTOR-*` recommendation lines) now names the specific verb that is the way out
  (`--discard-damaged-commits` for rows 4, 5 and 7; `--restore-queue-target --ref <ref>` for row 9), replacing
  earlier text that only said a crash-tail repair would not help.
- `prikk doctor --discard-damaged-commits`/`--plan-only`: new output lines — `acknowledged commit at sequence N
  (patch <id>)` or `unexplained tail -- the witness itself could not be read`; `N bytes saved to <path> before
  truncation` or `nothing to truncate -- the acknowledged commit is already gone from the WAL`; `this content may
  still be in your working tree` (only when true — this note is now computed correctly; it previously never fired
  at all); `plan only -- nothing written` or `damaged commit discarded`.
- Row 9's own refusal text (`commit`/`rollback-draft`/`seal`/`status`) names a concrete, runnable
  `--restore-queue-target` command rather than a placeholder `<ref>`: the session's own commit record's ref when
  one is readable, else the caller's current branch, else a direction to supply `--ref` and `--not-current-branch`
  explicitly. No internal words (`"durable, matching owner"`) remain in any of these four surfaces' own text.
- `prikk doctor --restore-queue-target --ref <ref> [--not-current-branch]`/`--plan-only`: new output lines —
  `restoring N queued commit(s) to <ref>:`, followed by one numbered line per queued commit (its own message, or
  `(no message)`, and the paths it touches); `<ref> is currently at: <description>` or `<ref> has never been
  published -- these would be its first commits`; the one-sentence uncertainty disclosure, "prikk cannot tell
  which branch these commits were made on; your current branch is assumed. If you made them with `--ref`,
  restore to that branch." (only when no commit record decided the ref and `--not-current-branch` was not
  given); `plan only -- nothing written` or the next-step line, "the N queued commit(s) now belong to `<ref>`;
  publish them with `prikk seal --allow-no-audit`". Replaces the original round-2 design's own `<ref>'s current
  tip is block <id>` and ambiguity-list lines, both removed per RFC 166 §14 (a tip-matching check answered
  nothing this verb actually needed, and let a queue be silently attached to the wrong branch).
- `prikk doctor --restore-queue-target` gains `--not-current-branch`: required to restore to a ref other than
  the caller's own current branch, or when the current branch cannot be resolved at all, whenever there is no
  commit record to decide the ref instead (RFC 166 §14). Without it, the refusal names both the current branch
  and the requested one, and never simply says to add the flag.

- A completable pointer lead reports `PRIKK-VERIFY-REF-POINTER-LEADS-LOG` and `doctor` now names
  `prikk ref complete <ref>` (RFC 165 R4) — the old, seal-specific "run signer-backed `prikk seal
  --allow-no-audit`" recommendation was wrong for a `branch create`/`tag create`/`merge`-shaped lead,
  which it could never actually apply to. A lead that fails R4's own rule stays
  `PRIKK-VERIFY-REF-DIVERGENCE`.
- `branch create`, `branch close`, `tag create`, and `sync adopt-tag` can now say `"branch <ref> has
  an interrupted publication; run `prikk ref complete <ref>` to finish it"` (`"tag <ref> has an
  interrupted publication…"` for the latter two) in place of the old, permanent-reading "already
  exists"/"already closed", when their own ref's own pointer is a completable lead; `merge` says `"ref
  <into-ref> has an interrupted publication; run `prikk ref complete <into-ref>` before merging into
  it"`, refusing before gathering evidence rather than building on a pointer its own log has not
  caught up to.
- `prikk doctor --rebuild-pointer-index [--plan-only]` is new (RFC 165 R5): prints, per ref, its state
  before and after, and every dropped lead or restored ref; refuses with `"<N> ref(s) have a
  completable lead; run `prikk ref complete <ref>` first -- a rebuild would drop an authorized
  transition: <ref list>"` over any completable lead anywhere, or with the ref log's own damage/tail
  message (below) over ref-log damage.
- `prikk compact --pointer-index`/`--received-index`/`--trust-policy` can now refuse with the live
  slot's own tail/damage message (the same text `seal`/`branch create`/`tag create`/`merge` already
  give for the pointer index specifically) before truncating or writing anything, when the slot
  `compact` is about to read and reduce itself ends in a torn tail — carried from RFC 164 round 2,
  landed here. `--plan-only` is unaffected.
- `prikk rollback-draft --append-inverse` has refused while another ref's own publication is
  incomplete (`ensure_no_incomplete_publication`, the same RFC 163 R3 refusal `commit` and six other
  writers already have a line for above) since RFC 163 — carried from RFC 164 round 2's own release-prep
  list; this is the first `CHANGELOG` mention it has had.
- The three generation-log tail refusals (`"back it up, truncate it to the named offset, then run
  `prikk verify`"`, from `compact`'s own precheck and from the rebuild above) now say `"run `prikk
  doctor --repair-tails`, then retry"` instead — `--repair-tails` already covers all three generation
  logs, and the old advice predated that coverage.
- `seal`, `branch create`, `branch close`, `tag create`, `sync adopt-tag`, and `merge` can now refuse
  with `"repository mutation is blocked by incomplete ref publication; run verify/doctor and use
  signer-backed seal retry"` before writing anything, when a *different* ref's own publication is
  incomplete (RFC 165 R3) — the same text `commit` already gave, now reachable from six more commands.
- The same six commands can also now refuse with `"the ref log has an incomplete tail at byte offset
  N (M byte(s) follow); `prikk doctor --repair-tails` truncates it"` before writing anything, when the ref log
  container has a tail with no pointer lead — zeros, random bytes, or a torn prefix left for a reason
  unrelated to a pending write (RFC 165 Addendum 1 §1, RFC 164 Rule D). Distinct from the refusal
  above on purpose: `commit` and every other non-publishing writer proceed over this shape instead of
  refusing, since a lead-free tail is not an incomplete publication and naming a seal retry for it
  would be misleading — only a writer that itself appends to the ref log must refuse over it.
- `verify` gains an `unreferenced remnants: N` line, plus one warning line per remnant naming the
  owner, the missing object, and its role (RFC 164 round 2 Rule E): `"object <owner> references
  missing <role> <id> -- re-run the import if you still have the bundle; otherwise it is harmless"` —
  the same canonical form (RFC 165 R6) the blocking version of this message below already used; the
  warning's own first draft carried an owner/missing-object type prefix the blocking form never had
  (`<role>` already names what kind of thing is missing — "parent block", "block patch", "snapshot
  blob" — so the type names repeated it), corrected before release rather than shipped and fixed later.
  `doctor` gains the matching `PRIKK-DOCTOR-UNREFERENCED-REMNANT` warning code. `verify --format
  json`'s own `verify-report-v1` schema is unaffected: item-level findings are out of its v1 scope,
  unchanged by this addition.
- `object <owner> references missing <role> <id>` no longer fires for a Block that is not itself
  reachable from committed state (RFC 164 round 2 Rule E) — it is the warning above instead.
- `seal`, `tag create`, `merge`, and `sync seal` can now refuse with the pointer index's own tail/damage
  message (`"the ref pointer index has an incomplete tail…"` / `"ref pointer index has a damaged
  entry…"`) before writing any object at all, not only at the later compare-and-swap step (RFC 164 Rule
  D); the message text is unchanged, only when it can fire moved earlier.
- A new author's first `commit` can now refuse with the author-key container's own tail/damage message
  before writing its blob, object-index entry, or updating the commit-index/lifecycle caches (RFC 164
  Rule D); the message text is unchanged, only when it can fire moved earlier.
- `verify`'s prose report gains one `trailing partial <file> bytes: N` line per Rule A file (the ref log's is
  `trailing partial ref log bytes: N`), plus a warning line
  naming the file, the offset, the byte count, and the repair when `N != 0`, plus a failure line on interior damage.
  It also gains one `trailing partial <type> container bytes: N` line per persisted object type (N7, above).
  `verify --format json`'s own `verify-report-v1` schema is unaffected by either: the new `AppendedFileTails` stage
  participates in the existing per-stage `evaluated`/`failed` reporting like any other stage, with no new field, and
  the object-container line lives under the pre-existing `Objects` stage the same way.
- `doctor` gains three new diagnostic codes: `PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL` (warning) and
  `PRIKK-DOCTOR-APPENDED-FILE-INTERIOR-DAMAGE` (error), one per Rule A file with a finding, and
  `PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL` (warning), one per object type with a finding (N7).
- Refusals that end: `"<container> has a damaged entry; run doctor before reading"` and `"generation log has a
  damaged record; run doctor before reading"` no longer fire for a plain trailing run of zero or random bytes at
  the end of one of these seven files, nor for a single corrupted header field (magic, version, or length) in an
  otherwise complete last record (§9.2) — only for genuine interior damage does, which now covers both shapes
  (previously silently repaired into a rollback, or rolled back by a reader before any repair ran, not reported
  at all).
- `prikk doctor --repair-tails` on a repository whose pointer-index generation log has interior damage: **names the
  file and says nothing was touched** (`"--repair-tails refuses: 1 file(s) have interior damage, not a tail --
  nothing was touched: pointer index generation log: …"`), the same uniform shape every other covered file's own
  damage already refused with; it used to print that generation log's own reader refusal verbatim (`"generation log
  has a damaged record; run doctor before reading"`), telling the user to run the very command they were already
  running.

### Changed — a repair is one recovery run, and a restore undoes the whole run (RFC 168 amendment A1)

Each repair the user runs has one run id, printed as `recovery/log, run <id>`, and its entries are grouped under it in `--recovery-list`. `--recovery-restore <run id>` undoes every step of the run in reverse order, after checking every condition, so a discard (its WAL cut and its commit witness rewrite) comes back byte-for-byte. The commit witness and `ref-name` are saved before a repair rewrites them, so their previous bytes are kept too. An interrupted restore finishes when it is run again, and a run that a later repair overlaps names that run to restore first. The log is unreleased in 0.49.0, so no earlier entry format is read.

### Added — one recovery log, and `doctor --recovery-list`, `--recovery-restore`, `--recovery-clear` (RFC 168 §3.1–§3.2)

Every repair that removes bytes from a framed file (the WAL, the pointer index, the other `--repair-tails` files, ten in all, and
the object index's lost ids) now appends them to `recovery/log` before it truncates, and names the entry in its output. The log is one
file, never truncated by a repair, and read by three commands: `--recovery-list` lists the entries; `--recovery-restore <id>
[--plan-only]` writes an entry back only when the file is still as long as the entry's offset, its prefix is unchanged, and the
files that give the bytes their meaning are unchanged, and it prints its plan first; `--recovery-clear [--plan-only]` removes
the saved content for good. Repairs written before this release are in `recovery/*.bytes` files: `--recovery-list` lists them as
older files, and no command writes or deletes them. `init` creates the log; a repository created earlier gets it at its first
write.

### Changed — repository state that cannot be rebuilt is written in place, not renamed (RFC 168 §3.3)

The current-branch pointer, the `FORMAT` marker, the commit witness and `ref-name` no longer depend on a rename for their
durability. The pointer and `ref-name` are truncated and appended; the marker is a one-byte overwrite; the witness is overwritten
from its first byte with its length set after, and never truncated first. A torn write of any of them is refused or rebuilt,
never read as cleared. The four rebuildable caches and the worktree files keep their replace (RFC 168 §3.4).

### Changed — a set switch or checkout marker names its target, and refusals name the exact command (RFC 168 §3.3)

A branch switch or checkout appends its target to the worktree marker. A refusal over a torn current-branch pointer under a set
marker, and the dirty-worktree refusals, now name the command that finishes the interrupted operation, such as
`prikk branch switch heads/other`. A marker without a target keeps the general wording.

### Fixed — an acknowledged commit damaged after the fact could read, and be removed, as a crash leftover (RFC 166, N6)

One flipped byte in the body of a queued commit's own last frame read exactly like an interrupted write: the
checksum no longer matched, and nothing past it decoded, so the reader could not tell "a process was killed
mid-write" from "this byte changed after the commit already finished." Before 0.49.0 that ambiguity always resolved
in favor of the crash reading — `verify` exited `0`, and `doctor --repair-wal-tail`/`--repair-tails` removed the
damaged record as a torn tail, silently, even though the commit had already succeeded. **Affected: every release
before 0.49.0.** 0.49.0 keeps a small acknowledgment record per active session (`.prikk/active/<name>/witness`,
written by the one function every appender — `commit`, `rollback-draft`, and a session's own queuing — goes
through) and checks it before answering: `verify` and `doctor` now report the damage and exit `1`, and `commit`,
`rollback-draft`, `seal`, and both WAL repairs refuse rather than discard or build on it. `prikk doctor
--discard-damaged-commits [--plan-only]` removes the acknowledged, damaged (or no longer present) record, saving
the bytes it removes first, the same way the WAL-tail repairs already do.

### Fixed — a crash during a commit after a session's first one could strand its own queue with no durable owner (RFC 166 §1.6)

**Affects 0.20.0 through 0.48.0.** Every commit, not only a session's first, rewrote `.prikk/active/<name>/ref-name`
by a durable truncate then a durable append; a crash landing between the two left the file empty while the queue
still held records, with no way to recover which ref owned it short of writing the name back by hand (see the
[troubleshooting entry](docs/src/guide/troubleshooting.md)). Measured at 12 of 300 kills of a second commit.
0.49.0 writes this file only on a session's own first commit, when it is still guaranteed empty — a tear there
leaves nothing to strand, since the queue itself is still empty too — closing the window entirely. `prikk doctor
--restore-queue-target --ref <ref> [--plan-only]` is the way out for a session already stranded this way (or by
a ref-name/witness disagreement reached the other way, RFC 166 D6) — the ref always comes from the caller, never
from the witness, and the file is now replaced atomically rather than by a second truncate-then-append.

### Added — two new `doctor` repair verbs, the ways out RFC 166's own acknowledgment record creates (D5)

- `prikk doctor --discard-damaged-commits [--plan-only]`: removes an acknowledged commit the active WAL no longer
  holds soundly, or declares it lost when nothing of it remains at all. `--plan-only` prints the same plan a real
  run would (the acknowledged sequence and its Patch id, the recovery file the removed bytes go to, and whether
  the content may still be in the working tree) and writes nothing; the real run saves the removed bytes first,
  all-or-nothing, then truncates the WAL, then rewrites the acknowledgment record to cover the resulting sound
  prefix. Refuses, writing nothing, over anything it does not act on (a substituted record, a healthy session, or
  ownership itself missing — each of those has its own different way out, or none).
- `prikk doctor --restore-queue-target --ref <ref> [--plan-only]`: gives a queued, un-owned commit its ref back.
  The ref always comes from the caller, never from the witness; `doctor` may show the witness's own ref as a
  hint. Refuses, writing nothing, when a witness exists and names a different ref, or when the requested ref's
  own current tip does not itself read soundly (the same check `seal` makes, run here without writing). The plan
  additionally lists every other published ref whose own current tip happens to hold exactly this queue's
  patches, when there is more than one, so a restore never attaches a queue to the wrong branch unannounced. The
  write is one atomic replace of the active ref metadata file, never the truncate-then-append an ordinary commit
  uses (safe only when the WAL is still empty, which it never is here).

### Changed — `commit`, `rollback-draft`, `seal`, and the WAL repairs classify the active session's queue against its own acknowledgment record before writing (RFC 166)

`commit`, `rollback-draft`, `seal`, `prikk sync seal --claim`, `doctor --repair-wal-tail`, and `doctor
--repair-tails` each read the active session's own commit witness and refuse, before any write, when it disagrees
with the queue in a way the queue's own sound prefix cannot explain — an acknowledged record no longer sound, no
longer present, substituted for a different one, or owned by a different ref than the witness itself names. A
witness that is absent, or that connectivity confirms is a drain an older binary's own seal left behind, changes
nothing (rule 3, exactly as before 0.49.0): removing a witness can never make a session read worse than it did
before this change existed. `doctor --repair-tails` additionally rebuilds a damaged or stale witness from the
queue's own sound records, when nothing else about the queue is at risk. Commit cost is unchanged on average (one
durable operation removed, one added); `verify` additionally recomputes the witness's own running hash over the
full acknowledged queue, catching a substituted *earlier* record a per-record check alone cannot see.

### Fixed — a killed `bundle import` or `sync accept` could leave a dangling forward reference no repair cleared

`bundle import` and `sync accept` each write more than one object per call, in whatever order their input carries
them, not in dependency order (an object only after everything it references is durable) — across object types,
and, within the same type, a child block could be listed before its own parent. An interruption partway through
`bundle import` could leave a Block durable while the Patch, Blob, or parent Block it names is not: `verify` then
failed for good, and none of the three `doctor` repairs cleared it — only re-running the same import cleared it,
in every case reproduced (25 of 25). Reproduced at 89 of 300 kills on 0.48.0 and 136 of 300 on 0.47.0 (an 80-file
bundle, cross-type order), and separately for within-type order on a multi-generation bundle. Present since
`bundle import` was first introduced. **Affected: 0.20.0 to 0.48.0.** `sync accept`'s own current write set
(patches, blobs, claims, tags — never a Block or RefState) was not found to exhibit this empirically, but is fixed
the same way on the same principle. Both writers now write objects in full dependency order (across and within
kinds), so an interrupted write leaves only complete objects behind.

### Added — `prikk ref complete <ref>` completes an interrupted publication (RFC 165 R4)

Closes N3's own gap (disclosed for `branch create`/`tag create`, and reached through `merge`: 10 of 300 kills on
0.48.0, 16 of 300 on the build carrying 0.49.0's own dependency-order fix). Every condition evaluated before any
write: the leading `RefState` verifies under the current trust policy, signed by an adopted maintainer key — **any**
adopted key, not only the one that started the publication; it chains to the log's own tip at the next sequence; its
target exists, with the kind the ref requires; for a publication that consumed the active WAL (`seal`, `sync seal`),
the retained WAL evidence still matches; and no complete damage sits anywhere in the ref log or the pointer index.
Any one failing refuses, writing nothing. `--plan-only` prints the same plan a real run writes from — the ref, the
leading `RefState` id, its signer key id, its target and kind, the log tip, the sequence, the completing key, and
any partial tail it would remove. The write is one signed ref-log record, by the completing key, through the exact
same completion path `seal`'s own DC-38 retry already used — never a new code path for the append itself.
`branch create`, `branch close`, `tag create`, `sync adopt-tag`, and `merge` now name `prikk ref complete <ref>` in
their own refusal when blocked by their own ref's completable lead, instead of a permanent-reading "already exists"/
"not confluent".

### Added — `prikk doctor --rebuild-pointer-index` re-derives the ref-pointer index from the ref log (RFC 165 R5)

The other way out: structural, never trust-filtered, no signing. Every ref's rebuilt state is its own newest record
in the ref log; a *current* pointer disagreeing with the log only re-enters trust when it is genuinely a lead (ahead
of the log, evaluated against R4's own rule above) — a lead that fails is **dropped** and named; a merely *stale*
pointer (behind the log, the common cause: a damaged newest pointer-index record falling back to an older, sound
one) is **restored**, never conflated with a dropped lead. Refuses, writing nothing, over ref-log damage or a tail
(repair that first), or any completable lead anywhere in the repository (complete it first — a rebuild would
otherwise drop an authorized transition). A complete damaged pointer-index record is not a refusal reason — serving
past it is this verb's own purpose. `--plan-only` prints the same plan a real run writes from: every ref's state
before and after, and every dropped or restored ref. The write truncates the pointer index's other slot, writes the
rebuilt records, and switches the generation log atomically, the same mechanism `compact` already uses for the same
container.

### Added — `prikk doctor --repair-tails` (RFC 164 Rule C)

One repair for every tail RFC 164 Rule A defines, across every file that has one: the WAL, the pointer index, trust
keys, trust policy, author keys, the received index, the ref log, and the three generation logs. Reads all ten once before
touching any of them; if any one has interior damage, refuses immediately, naming every such file, and truncates
nothing anywhere. Otherwise truncates each file's own tail under that file's own lock, saving the removed bytes to
`recovery/log` first. `--repair-wal-tail` and `--repair-pointer-index-tail` stay, unchanged, as the single-file
forms; `--repair-tails` cannot be combined with them or with `--repair-index`/`--repair-main-ref` in one invocation.

### Fixed — trust keys, trust policy, author keys, the received index, and the three generation logs read a tail by
position, the same rule the WAL and the pointer index already had (RFC 164 Rule A)

Before this release, a torn *prefix* at these seven files read as a repairable-looking tail, but 100 or more zero or
random bytes at the same position — the shape a crash more often actually leaves — read as *damage*: `trust
maintainer add`, a commit, or `bundle import` refused reading it ("\<container\> has a damaged entry"), a generation
log's own reader refused every command that resolves a ref (on the pointer index's own log) or just `compact` (on
the other two), and no repair verb existed for any of the seven. Now: the tail is everything after the last sound
record, whatever its shape (a torn prefix, zeros, or garbage), the same rule RFC 162 rule 3 already gave the WAL and
the pointer index. Readers tolerate it; writers still refuse to append behind it (RFC 163, now catching every shape
too, not only a torn prefix).

### Changed — `verify` and `doctor` now read all seven RFC 164 Rule A files directly, every run (RFC 164 Rule B)

`RepositoryVerification` gains `appended_file_tails: Vec<AppendedFileTailStatus>` (both new, `#[non_exhaustive]`
types) — one row per file, reporting a tail (a warning, never failing `verify` alone) or interior damage (a failure)
independently of whether some other check happens to touch the file first. `has_item_failure` now also considers a
row's own interior damage. `RepositoryVerification` was already `#[non_exhaustive]`; this is additive.

### Fixed — RFC 164 §9 and §9.2: a complete record is never a tail, even when it is last, however it is corrupted

**§9** first corrected Rule A's own "whatever its shape": a *complete* record (full header, full claimed body)
whose checksum or envelope fails is damage, even when last, not a tail — closing the body-byte shape of the Security
entry above for the seven Rule-A files it introduces this release (never shipped with the defect) and for the
pointer index. Measured on a release build before fixing: a single flipped **body** byte in a real trust-policy
snapshot, then the pre-§9 `--repair-tails`, silently re-trusted a key that snapshot had just revoked, with `verify`
exiting 0 throughout.

**§9.2** found §9 itself incomplete: it decided "complete" from the header's own magic, version, and length fields
— but any one of those three can itself be the single corrupted byte, with the checksum and body untouched, and a
flipped **header** field rolled readers back *before any repair ran at all* (the Security entries above). Corrected:
the checksum decides. At a tail candidate, if the stored checksum verifies — recomputed with the format's own real
magic and version constants, over either the claimed length or the length to the end of the file — the record is
complete, whatever its stored header fields say. One shared helper (`complete_by_checksum`, beside
`sound_frame_after_partial`), called by all six decoders (trust keys, trust policy, author keys, the received
index, the generation logs, the pointer index) and their write-side tail scans alike. Verified exhaustively: every
single byte offset of a last record, across all six decoders, is now asserted never to decode as a tail (a
store-level, decode-only test per decoder); on a release build, flipping every offset of a real last record (263
offsets, across the trust policy, the pointer index, and its generation log) produced zero rollbacks, before or
after the repair, in every case. The WAL keeps RFC 162 rule 3 unchanged throughout: removing its own damaged last
record loses a queued, saved, and disclosed commit (N6), not a rollback of trust or ref state.

### Added — every persisted object type's own short tail is now reported (RFC 164 Addendum 1, N7)

`verify`/`doctor` now print a `trailing partial <type> container bytes: N` line for every persisted object type's
own container (0 for a clean one) — a reporting-only aggregate of the same tail-by-position count the container
scan already computes; no reclassification, and no repair (per the review's ruling: these report, they do not get
`--repair-tails` coverage this release). `RepositoryVerification` gains `object_container_tails:
Vec<ObjectContainerTailStatus>` (both new, `#[non_exhaustive]`). A new `doctor` code,
`PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL` (warning), names one when found.

### Changed — `seal`, `tag create`, `merge`, and `sync seal` check the pointer index before writing a
Patch or Block; a new author's first commit checks the author-key container before writing anything
(RFC 164 Rule D)

Each of these commands' own content-object write (a Patch, a Block) now happens only after the pointer
index's own tail/damage check — the same check `RefStore::ensure_pointer_index_has_no_tail` already ran,
redundantly, at the later compare-and-swap step every publication performs — moving it earlier means a
refusal over the tail or interior damage no longer leaves an unreferenced object behind for a retry to
skip past. `branch create` needed no change: it writes no content object of its own before reaching the
pointer index at all. A new author's first commit gets the same treatment for the author-key container:
the check that used to run immediately before the WAL append now also runs before the commit's blob,
object-index, commit-index, and lifecycle-cache writes. A commit by an already-recorded author key id, or
a publication whose pointer-index entry is clean, reaches neither check's own refusal path and is
unaffected.

### Changed — a stored Block's own dangling reference is damage only when the Block is itself
reachable from committed state; otherwise it is a harmless remnant (RFC 164 round 2 Rule E)

Before this round, a sealed Block whose `parent_block_ids`, `patch_ids`, or `snapshot_blob_ref` named
an object that does not exist always failed `verify`/`doctor`, whether or not anything in the
repository still needed that Block — the common shape a killed `bundle import`/`sync accept` leaves
behind even after this release's own dependency-order fix (above) closes the easy case. Now:
`verify`/`doctor` compute, fresh on every run, every object id reachable from committed state (a ref,
a received pointer, a queued patch, or a sealed block reached from them). A Block with a dangling
reference is damage, exactly as before, only if it is itself reachable this way; otherwise it is an
**unreferenced remnant** — `RepositoryVerification` gains `unreferenced_remnants: Vec<UnreferencedRemnant>`
(new, `#[non_exhaustive]`) — reported as a warning, never failing `verify`. No command removes a
remnant in 0.49.0. A remnant made reachable afterward (a new branch created over it, say) is
reclassified as damage on the very next run, since reachability is never cached. Scope, this round:
only a Block's own three reference fields get this treatment; `RefState`'s and `Tag`'s own reference
fields are not existence-checked at all today, independent of this change.

### Changed — a ref publication reads the ref log once, not three times, and a commit's own
write-path precondition no longer checks every ref's whole history (RFC 165 R1, R2)

**R1 (F1):** `classify_state`'s own replay of the ref log is now threaded through the append's
idempotency check and the post-write agreement check, instead of each reading the whole shared
container again — the pointer-index and ref-log container locks stay held across the whole critical
section, as before, so nothing else can write in between. The post-write check became a ranged
read-back of exactly the bytes just appended, compared byte for byte with what was written, rather
than a third whole-container read. Measured: 3 whole reads before, 1 after, at generations 4, 64 and
1,024; about 1.8× faster at depth 1,024 (release test binary). **R2 (M8):** `ensure_no_incomplete_publication`
(the precondition `commit`, `seal`, `branch create`, `branch close`, `tag create`, `sync adopt-tag`,
`merge`, `sync seal`, `add_trusted_maintainer`, `rollback-draft`, and `doctor`'s own repair path all
share) no longer calls `verify_refs` at all — it now does one pass over the pointer index and one over
the ref log container, comparing each ref's newest pointer with its newest log record, and still
refuses on a damaged record, candidate debris, or a settled publication whose active WAL has not
drained (`has_incomplete_active_cleanup`, unchanged). `verify`/`doctor` keep the fuller per-ref
checks (chain continuity, signature-envelope structure, missing-object detection) this precondition
never needed. Measured (release build, three samples each): 1 ref 62 µs → 62 µs (noise), 100 refs
6.3 ms → 108 µs, 400 refs 74 ms → 417 µs, **4,000 refs 6.8 s → 4.4 ms**.

### Changed — every publication refuses while another ref's publication is incomplete, before its
own first write (RFC 165 R3)

`seal`, `branch create`, `branch close`, `tag create`, `sync adopt-tag`, and `merge` now call the same
precondition `commit` already did, before any write — scoped to exclude the ref each command is itself
about to publish, so a `seal` retrying its own interrupted publication (DC-38) is never blocked by the
very state it is about to resolve. A `seal` of an *unrelated* ref, or any other publication, can no
longer proceed while a different ref's publication is torn, and so can no longer append behind it or
otherwise bury it further. A refusal here writes nothing. **`sync seal` is unchanged**: its own
existing, unscoped precondition calls stay as they are — it remains locked out of its own interrupted
publication, a known, disclosed gap carried to the next round, not worked around here.

### Fixed — a corrupted (not torn) last record was read as a torn tail: trust policy or ref state could silently revert, for example a removed maintainer key coming back

**Code history (when the shape first shipped) and measurement (which released versions were actually tested) are
kept apart below** — the code dates to 0.20.0 for all three files, but only 0.46.0, 0.47.0, and 0.48.0 were
measured; earlier releases are not confirmed either way.

**Measured with one reader per file** (`trust maintainer check` for the trust policy, `branch list` for the
pointer index and its generation log) — not every reader; round 2's own exhaustive, all-reader sweep against the
*fixed* 0.49.0 build is what the "every reader" claim is good for, not these historical releases.

| released | trust policy, last snapshot | pointer index, last record | pointer-index generation log, last record |
|---|---|---|---|
| 0.46.0 | **length field flipped:** `trust maintainer check` reports the removed maintainer trusted again; `verify` exits **0** (0.46.0's `verify` does not read the trust files at all) | **length field flipped:** `branch list` shows the previous publication's tip; `verify` exits 1 | **length field flipped:** `branch list` resolves the previous (stale) slot; `verify` exits 1 |
| 0.47.0 | the same | the same | the same |
| 0.48.0 | **length field flipped:** the same, `verify` exits **0** | **every byte, header or body, flipped:** `branch list` shows the previous tip, with **no repair run at all**; separately, `doctor --repair-pointer-index-tail` on a **body**-flipped record removes it, reverting the tip itself | **refuses** (0.48.0's own one-byte-body rule rejects any length other than exactly one, so a length flip never resolves as a tail here) |

A flipped **magic** or **version** byte is refused on every released version measured — that rollback shape existed
only in this release's own, unreleased Rule A (RFC 164), never in a shipped version. **Code first shipped in 0.20.0**
(trust policy: `2827fab7`; pointer index: `0550e340`; the three generation logs: `b33d1942`) — confirmed from
history, not measured directly; the measurements above are 0.46.0 through 0.48.0 only. **Affected: 0.46.0 through
0.48.0 (measured); the same code shipped from 0.20.0, not independently confirmed on 0.20.0–0.45.0. No advisory
(disclosure only, per the owner's ruling). Action: upgrade; `verify` now detects and reports every shape above.**

Fixed in this release by RFC 164 §9 and §9.2 (below): completeness is decided by the checksum, not by whether the
header's own magic, version, or length happens to look valid.


## 0.48.0 — 2026-09-30

### Security

- **Memory and bytes read followed everything the repository stored** (RFC 102): every object write read its whole
  container into memory to learn its own length, and every object read did too, to decode one record. Content
  received from a peer through `bundle import` or `sync accept` is bounded per object (0.47.0), but not in total, so
  received content could make every later command's memory and reads grow in proportion to everything already
  stored, not to what that command itself touches. **Affected: 0.20.0 to 0.47.0. No advisory. Action: upgrade.**
- **Known, not fixed:** `verify`'s resynchronisation is quadratic on crafted content in a damaged or torn file (about
  14 s at 2 MiB) — see the known limitations in `current-state.md` (M5). Fixed in 0.49.0.

### Upgrading

- **The first `seal` (or `merge`, or `sync seal`) after upgrading walks the whole history once**, the same full
  lineage walk every `seal` did before this release: the replay-verified record a checkpoint anchor depends on is
  keyed to the crate version, so an upgraded binary trusts no prior version's cache. At depth 1,024 that walk is
  0.47.0's own cost (about 1.8 GiB and several seconds; see the `seal`/`merge`/`sync seal` entry below). `prikk
  verify` also refills its own record the first time it runs after upgrading.
- Two refusal messages changed their text: an object container that is a directory now reports the operating
  system's "Is a directory" (was "not a regular file"), and one that is a FIFO with no reader now reports "No such
  device or address" (same). A container frame whose header claims an implausible length (or a trust-policy record
  claiming an implausible key count) is now refused with a bounded-allocation message instead of aborting the
  process. `doctor --repair-wal-tail` on a damaged record (not a true torn tail) now refuses and leaves the file
  untouched, where it used to truncate the file; see Output changes below for the exact before/after text of every
  changed message.
- Rust callers of `prikk-store`: `RepositoryVerification` gained ten fields across this release (`InterruptedAppend`
  handling, `connectivity_issues`, `trailing_partial_object_index_bytes`, `object_index_interior_damage`,
  `trailing_partial_pointer_index_bytes`, `active_wal_ordering_issues`, `received_ref_item_outcomes`,
  `active_session_count`), `WalRepair` gained `recovery_file` and `complete_records_removed` (RFC 163, N6: how
  many of a truncated tail's bytes are complete, if damaged, records), and `IndexRepairReport` gained `lost_ids` and
  `recovery_file`. `InterruptedAppend`, `ConnectivityIssue` and `PointerIndexRepair` are new,
  `#[non_exhaustive]` types, and `repair_pointer_index_tail` is a new function. Every one of these types was
  already `#[non_exhaustive]`, so this compiles unchanged if constructed and matched only through the crate, per
  the existing convention — construct and match with `..`. `WalReplay` gains two methods, `damage_summary` and
  `damaged_record_error` (the text behind the "run doctor for diagnosis" refusal in Output changes below); adding
  a method is additive, not a break, for any caller that does not itself define a trait of the same shape.
- A script that greps `prikk verify`/`prikk doctor` output for "interrupted append… no index entry names it" should
  instead check for the `object-connectivity` stage and `connectivity_issues`, and for the plain "interrupted
  append" warning (index membership is no longer part of either message).

### Output changes

- `prikk doctor --repair-wal-tail` on a WAL with a damaged record: **refuses (exit 1) and leaves the file
  untouched**; it truncated the file and exited 0 ("preserved 0 record(s)").
- `prikk verify` and `prikk doctor` on a WAL, an unsealed object index, or an author key index whose first record
  claims a length that is not its own, with a sound record behind it: **exit 1 with a finding** (`WAL record at
  offset 0 failed verification: … damage, not a torn tail`, and `PRIKK-DOCTOR-VERIFY-WAL-RECORD-INCOMPLETE` now
  adds `; N sound record(s) follow it and are intact`); they exited 0.
- `prikk verify` and `prikk doctor` on an author key, trust key or trust policy container with a damaged entry (a
  snapshot whose body will not decode included): **exit 1**, `<container> has a damaged entry; run doctor for
  diagnosis`; they exited 0.
- `prikk doctor --repair-wal-tail` now **writes a recovery file first**: its output gains `the N removed byte(s)
  are saved, exactly, in recovery/log, run <id>`.
- The refusal of `prikk commit` (and of any command that mutates over a damaged active WAL) now names the damage
  and points to `doctor` for diagnosis: `active WAL has a damaged record (damaged record at byte offset N; K
  sound record(s) follow it); run doctor for diagnosis before committing`, where it said `active WAL has a damaged
  record; run doctor before committing`.
- `prikk doctor --repair-index` on an index that is not byte-for-byte the encoding of its sound entries (a torn append, even with the
  right entries as a set): **rewrites it**; it answered "nothing to repair".
- `prikk doctor --repair-index` when an id the old index named cannot be re-derived from the containers: **exits non-zero**, names every
  lost id on stderr together with any work still referencing it, and names the recovery file it wrote them to; it exited 0.
- `prikk verify` and `prikk doctor` on a repository whose only fault is damage to the object index itself (any shape, structural or a torn
  tail): **exit 0** (a reader scans the containers instead of refusing); they exited 1, naming the damaged index.
- `prikk verify` on a repository where a sealed block's state, a queued patch, or a ref tip references an object that cannot be read:
  **fails, naming the referencing work** (`object-connectivity` stage); before, the same defect was invisible whenever the object's own
  index entry had already been dropped (by a prior `--repair-index` run, or because it was never indexed).
- `prikk doctor` on the same repository: **now also fails**, naming the connectivity problem (`PRIKK-DOCTOR-OBJECT-CONNECTIVITY`); it
  used to exit 0 with `errors=0` even while `verify` refused the same repository.
- `prikk verify` and `prikk doctor` on an interrupted-append frame in an object container, while connectivity separately reports a missing
  or unreadable object of that same container's type: the frame is now reported as **possibly holding the missing object, naming it** --
  it used to be called an unreferenced remnant regardless, contradicting the connectivity finding beside it.
- `prikk verify` and `prikk doctor` on a trailing partial or interior-damaged object index, or a trailing partial pointer index: **now print
  a warning line** naming the byte count or the damage; both used to accept the same state (correctly, as a cache or a repairable tail)
  without saying anything about it.
- `prikk verify` and `prikk doctor` on a WAL or pointer-index tail of 100 or 4,096 zero bytes, or 100 random bytes, with nothing sound
  behind it: **exit 0 with a warning**, and `doctor --repair-wal-tail` (or the new `--repair-pointer-index-tail`) repairs it; they exited 1
  forever, and the repair refused.
- `prikk doctor --repair-pointer-index-tail` is new: truncates an incomplete trailing pointer-index record, saving the removed bytes to
  `recovery/log`, exactly as `--repair-wal-tail` does for the WAL.
- `--help`'s `bundle`/`sync accept` blocks now note that `--max-object-bytes` bounds an object's **encoded** size,
  content plus a 69-byte header, so a file of N bytes needs a bound of N + 69 (already true; only the help text
  was silent about it).
- A size-bound refusal or description under 1 MiB now renders in **KiB** instead of a useless "0.0 MiB"
  (`incoming.max-object-bytes` set to a few thousand bytes, for instance).
- `seal`, `branch create`, `tag create` and `merge` now **refuse before appending to the ref pointer
  index itself** when it ends in an unclean tail, naming the byte offset and `prikk doctor
  --repair-pointer-index-tail`; before, the publication appended behind it, and `verify` then failed for
  good after (RFC 163, N1). **Not a claim that the command writes nothing at all**: a publication may
  already have written its own new, ordinary content-addressed objects (a ref-state, a block, an index
  entry) before reaching this check; nothing references them until the pointer index is actually
  updated, `verify` still exits 0, and a retry after the repair reuses them rather than writing them
  again.
- `trust maintainer add`/`remove` (each only when it would actually append) now **refuse before writing
  anything at all**, and a `bundle import` refuses **before even the bundle's own objects are written**,
  when the trust-key, trust-policy or received-index container (respectively) ends in an unclean tail,
  naming the byte offset and the manual way out (back the file up, truncate to the named offset, run
  `verify`); before, the write appended behind it, and `verify` then failed for good, with
  `seal`/`commit`/`compact` refused too depending on the file (RFC 163, N2's burying half; a repair verb
  for these three is 0.49.0). An operation that appends nothing to one of these files (re-adding an
  already-adopted key) is unaffected by a tail on it. `trust maintainer add` addressing a torn
  **trust-policy** tail while the trust-key container stays clean: fixed the same round, after review, to
  decide both containers' tails before either is appended to — the first shape left the trust-key
  container written and the policy container refused, a half-applied write (RFC 163 §2 Addendum 2). The
  received-index check is a new whole read (`bundle import` reads nothing there today), measured on a
  release build against a lean tail-only walk that decodes no entry: 1,000 entries (159 KB), 182 µs
  against 256 µs for a full decode; 10,000 entries (1.6 MB), 1.65 ms against 2.01 ms — both linear in the
  file's own size, a bounded saving rather than a different complexity class.
- A commit by an author key id this repository has not recorded material for yet now **refuses before
  appending to the author-key container itself** when it ends in an unclean tail, naming the byte offset
  and the manual way out; before, the write appended behind it, and `verify` then failed for good, with
  `commit` refused too (RFC 163, N2's burying half; a repair verb is 0.49.0). **Not a claim that the
  commit writes nothing at all**: its own new blob content and object-index entry, and the commit-index
  and lifecycle caches, are already written by the time this check runs (the author-key container is the
  last thing a commit checks, immediately before the WAL append that would queue it) — ordinary,
  content-addressed or self-verifying, referenced by nothing until the commit itself succeeds; `verify`
  still exits 0, and a retry after the truncate reuses them. A commit by an author key id this repository
  has already recorded material for is unaffected by a tail on this file.
- `trust maintainer add`, a commit, and `bundle import` on the trust-key, trust-policy, author-key or
  received-index container with **100 or more zero or random trailing bytes** (damage under these four
  files' own pre-0.48.0 shape rule, not a tail the refusal above covers): still `<container> has a
  damaged entry; run doctor before reading`, unchanged in behavior, now with a `troubleshooting.md` entry
  that says so and gives no truncation advice for it.
- `prikk doctor --repair-wal-tail` now **names when the bytes it removed include one or more complete
  records**, naming how many: `the N removed byte(s) include M complete record(s) -- a write the WAL's
  own shape says finished, not one a crash interrupted`; before, a removed record the user had been told
  was committed was indistinguishable in the output from a genuine interrupted append (RFC 163, N6).
- `prikk compact` (`--pointer-index`, `--received-index`, `--trust-policy`) now **refuses before writing
  anything** when that container's own generation log ends in an unclean tail, naming the byte offset and
  the manual way out; before, `compact` appended its new generation record behind the tail, and `verify`
  then failed for good after (RFC 163, §9). `compact --plan-only` is unaffected, since it writes nothing.

### Fixed — an index repair could make `verify` blind to a damaged object, a torn index append made every command refuse, and a WAL or pointer-index tail was fatal or repairable depending on its shape (RFC 162)

Three defects the external review measured. **Only the first was introduced within this cycle** (by the round that closed incident 6,
F3 Addendum 1's own ruling that the object index witnesses commitment); **the other two are older, and a user of 0.47.0 is affected:**

- **`doctor --repair-index` could turn a detected damaged object into a clean `verify`.** The repair rebuilt the index from the containers
  and dropped the entry it could not re-derive; `verify` then read the corresponding frame as an *interrupted append* ("no index entry
  names it, so nothing references it") rather than damage, even though a queued or sealed commit still referenced the object. **The object
  index is now a pure cache and is never evidence of anything.** A reader (`prikk cat`, `verify`, …) that finds it damaged scans the
  containers in memory instead of refusing; a writer that finds it damaged — or carrying an unresolved trailing partial, even without an
  outright item failure — rebuilds it on disk, under the object-store lock, before appending, so a write never buries a torn index tail.
  `verify` no longer asks the index whether an unparseable object-container frame is damage. It asks connectivity instead: every object a
  sealed block's state, a queued patch in any active session's WAL, or a ref tip references must exist and read; an unparseable frame is
  reported as possibly holding a missing object connectivity found, and named as one, rather than being called an unreferenced remnant,
  whenever connectivity reports anything missing of that container's own type -- an unreferenced remnant (a warning) otherwise.
  `--repair-index` itself never forgets silently: an id the old index named that the rebuild cannot re-derive is written to a durable file
  under `recovery/log`, named on stderr together with any work `verify`'s own connectivity check still finds referencing it, and the
  command exits non-zero. **`doctor` now fails wherever `verify` fails on connectivity** -- its own health check used to stay clean after
  an index repair even though `verify` still refused, because nothing in `doctor`'s own issue list ever consulted the connectivity finding.
  And the object index's own trailing-partial or interior-record damage, and the pointer index's own trailing-partial tail, now get a
  warning line from both `verify` and `doctor` -- accepted, since each is a cache or a repairable tail, but no longer silent about it.
- **A torn object-index append, then one commit, made every command refuse** ("nothing to repair" from `--repair-index`, since it compared
  only the *set* of sound entries, which the torn bytes never changed). `--repair-index` now rewrites whenever the file is not byte for
  byte the encoding of its sound entries — a torn tail included, not only a relocated or missing entry. **Not new in this cycle:**
  measured in the released 0.46.0 and 0.47.0 binaries by the external review; `--repair-index`, added in 0.40.0, never closed this exact
  case, and before 0.40.0 the same class of index damage failed `verify` for good with no repair a user could reach at all (this
  project's own 0.40.0 entry: "there was no way forward"). Affected at least since 0.40.0.
- **A WAL or pointer-index tail was fatal or repairable depending on its length and content**, because a tail was defined by shape (a
  header that claims more bytes than remain) rather than position: 30 zero bytes repaired, 100 or 4,096 did not, because they parsed as an
  *invalid* frame rather than a partial one, and an invalid frame with nothing sound behind it was reported as damage forever, not as a
  tail. **A WAL or pointer-index tail is now everything after the last sound record, when no sound record follows, whatever its shape** —
  zeros, garbage, or a torn prefix. `doctor --repair-wal-tail` and the new `doctor --repair-pointer-index-tail` truncate it and save every
  removed byte first, exactly as before; a sound record anywhere behind the partial frame is still damage and still refused. The pointer
  index cannot be derived from the ref log (a single durable append there *is* the publish, made before the corresponding ref-log record,
  so a crash between the two leaves the pointer index legitimately ahead of the log — a state the pointer index alone records), so it gets
  the WAL's own tail repair rather than the object index's rebuild-from-elsewhere treatment. **Not new in this cycle:** measured in the
  released 0.46.0 and 0.47.0 binaries by the external review. The WAL's shape-based tail classification predates this cycle by a wide
  margin — present in the source at every tag this project has checked directly, 0.0.1 through 0.47.0 (see the `--repair-wal-tail` entry
  below). The pointer index side has had no way out at all since the pointer index itself first shipped, in 0.20.0.

### Changed — `RepositoryVerification` gains a connectivity stage and field, `IndexRepairReport` gains lost-id fields, and a new `PointerIndexRepair` type

`RepositoryVerification` gains the `ObjectConnectivity` stage and `connectivity_issues: Vec<ConnectivityIssue>` (a new, `#[non_exhaustive]`
report type: the referenced object, its type, the referencing work, the active session the referencing queued patch belongs to, and why it
could not be read). It also gains `trailing_partial_object_index_bytes: Option<usize>`, `object_index_interior_damage: Option<bool>` and
`trailing_partial_pointer_index_bytes: Option<usize>` -- the object and pointer index's own tail/interior state, reported the same way the
WAL's `trailing_partial_wal_bytes` already was. `IndexRepairReport` gains `lost_ids: Vec<ObjectId>` and `recovery_file: Option<PathBuf>`.
`doctor --repair-pointer-index-tail` is a new command, backed by a new `PointerIndexRepair` type (`#[non_exhaustive]`, shaped like
`WalRepair`). All three existing types were already `#[non_exhaustive]`; no existing field changes meaning, and no struct literal or
exhaustive match outside `prikk-store` was already possible for any of them.

### Fixed — every object write read its whole object container to learn its length

Writing an object appends its record to a container file and records the record's offset in the index; the offset is the container's length
just before the append, and it was learned by **reading the whole container into memory**. So a command's memory followed everything the
repository stored, and a first commit or import of many files read quadratic bytes. A second whole-file read of the same kind sat in reading
an object back: the container was read in full to decode one record at a known offset, and a third in the writer's own upkeep: after each
object write it re-read the whole object index to pick up the entry it had just appended. The offset now comes from a stat of the very
file the record is appended to, an object is read from a positioned read of its own frame (and the frame's claimed length must agree with
the index's, so a damaged frame header is a finding, not an allocation), and the writer reads only the index bytes appended since it last
looked; nothing about what is stored changes (the same index entries, byte for byte, and the same refusals: a symlink, a directory, a FIFO
or a missing container is still refused). Measured on the release build against 0.47.0's, on this machine at a 1-minute load of about 2: a `commit` that adds **one
small file** to a repository whose blob container is 256 MiB peaked at **266 MiB, and now at 22 MiB** (64 MiB container: 74 → 22 MiB;
8 MiB container: 22 → 21 MiB, so it no longer follows the container: +1.4 % from 8 to 256 MiB); a **first commit** of 4,000 files of 20 KB
read **162 GB and now reads 81 MB** (16.2 s → 0.3 s), about the size of the files themselves and doubling as the count doubles (1,000
files: 10.1 GB → 20 MB, 2,000 files: 40.5 GB → 40 MB); a first commit of 8,000 files of 40 bytes read 9.4 GB and now reads 1.6 MB.
`prikk verify` on a repository whose object container has a damaged frame header (a length of 2^62, say) reports the damage and exits
non-zero, as 0.47.0 did with a different message, and never aborts. Two refusals change their message: a container that is a directory
now reports the operating system's "Is a directory", and one that is a FIFO with no reader "No such device or address", where both reported
"not a regular file"; each is still refused before anything is written or indexed, and a FIFO is still never blocked on.

### Fixed — `verify` reported an unreadable indexed record as clean, and a damaged length could abort a command

`prikk verify` on a repository whose object index names a record that cannot be read now reports it as a failed object item, naming
the object id and the offset, and exits 1. Before, a container frame whose header claimed more bytes than remained was tolerated as a
torn tail (the harmless remnant of an interrupted append) and the index pass skipped the entry that named it, so a repository whose
only blob had a header claiming 2^62 bytes printed `object items: 0 scanned, 0 failed` and **exited 0**; an interrupted append never
has an index entry, because the index is written after the record is durable, so an indexed record that cannot be read is damage. A
record no index entry names, with the same header, is still a torn tail. A trust-policy record claiming 2^32 keys with a matching
checksum (the checksums are unkeyed) reserved about 100 GB for them and aborted the process; it now reserves no more than its bytes
could hold and is refused. `init` on an existing repository no longer reads every object container and the object index whole only
to see that they exist.

### Fixed — `doctor --repair-wal-tail` could delete intact queued commits after a damaged record

Every framed reader (the WAL, the object containers and index, the ref log, the pointer, received, author-key and trust indexes, the
generation file) took a frame whose header claimed **more bytes than remained** for a *torn tail*, the harmless remnant of an
interrupted append, **whatever sound records followed it**. A damaged length in the first of two queued commits therefore made the second
commit part of the "tail": `verify` and `doctor` exited 0, and **`doctor --repair-wal-tail` truncated every byte** (measured on 0.47.0: a
702-byte WAL, "truncated 702 byte(s), preserved 0 record(s)"). The WAL's trailing-partial classification and the repair verb are both in
the source at every tag checked (0.0.1, 0.1.1, 0.10.0, 0.19.0, 0.30.0, 0.40.0, 0.47.0), so every release from 0.0.1 is presumed affected;
the loss itself was measured on 0.47.0 only. One rule now serves every reader: **a torn tail is a prefix of
one well-formed frame, and nothing else.** If a sound frame (magic, valid header, a body that passes its checksum) starts anywhere in the
remainder, the partial frame is **damage**: a failed item at its offset, decoding resumes at the sound frame, and only a true tail after the
last sound frame counts as one. When the evidence is ambiguous (a sound frame inside the payload of a genuinely torn one) the answer is
damage, never tail: the cost of a false "damage" is a refused repair and a manual step, the cost of a false "tail" is lost data. A repair
never removes a sound frame: `doctor --repair-wal-tail` truncates only a true torn tail, exactly as before, and on damage it **refuses**
and leaves the file byte for byte as it was, naming the damaged offset and the number of sound records behind it; `doctor --repair-index`
rebuilds from containers read under the same rule, so the sound frames behind a damaged one are indexed; a ref publication beside a damaged
ref-log record appends after it and truncates nothing. For the formats whose records have a fixed width (the object index, the generation
file) or a bounded one (the two key indexes) a header that claims a length no record could have is malformed **even with nothing behind it**.
`verify` and `doctor` now also report a damaged entry in the author key index and the trust key and trust policy containers (a policy
snapshot whose body will not decode was refused by `trust maintainer list` and by nothing else). **Still a torn tail:** a WAL, container or
ref-log file whose *only* damaged record has nothing sound behind it and a header that could be a real record's, since a genuine interrupted
append looks exactly the same; so `doctor --repair-wal-tail` **saves every byte it removes** to `recovery/log` (durably, before it truncates,
naming the file), and a repair that was wrong about what it removed loses nothing.

### Changed — breaking once: `RepositoryVerification` and `WalRepair` gain fields and are now `#[non_exhaustive]`

`RepositoryVerification` gains `object_interrupted_appends` (the unparseable, incomplete object-container frames, reported as remnants
unless the object-connectivity stage separately finds referencing work that still needs the object one might have held — index
membership plays no part, above — each an `InterruptedAppend`, a new report type, itself `#[non_exhaustive]`), and `WalRepair` gains
`recovery_file` (the file that holds the bytes a WAL repair removed, `None` when it removed none). A struct literal, or an exhaustive destructuring, of either type outside `prikk-store` stops
compiling; both types are now `#[non_exhaustive]`, so the next field does not break anyone again. Read their fields and match with `..`. The
command line is unaffected.

### Fixed — an object container or the object index that only crashed failed `verify` for good after its next write

An object container's record is made durable before its index entry is appended, and the writer appends past a crash-torn frame by design.
On 0.47.0 (and earlier) a torn frame followed by later commits made `prikk verify` fail permanently ("container checksum mismatch", with no
repair) when the later bytes ran past the torn frame's claimed length, and silently skipped the later objects when they fell short of it
(`1 scanned` where three were stored). **An unparseable frame is now classified by connectivity, not by index membership** (RFC 162 rule 2,
above): it is an *interrupted append* — a warning naming its offset, `verify` exits 0, `doctor` warns — when connectivity finds nothing of
that container's own type still missing; it is a failed item, naming the referencing work, when connectivity finds something missing. Every
later object is scanned and read either way. The active WAL has no such case (its append refuses past a tail); the shared ref log keeps a
failed item for a torn frame that another ref published past, because nothing at the reader names a ref-log record (a tail that is still the
last frame is tolerated as before).

### Changed — `seal`, `merge` and a `sync` catch-up no longer walk the whole history

Sealing a block derived the state it signs by replaying every ancestor block from the start, keeping a copy of
the tree's state for each — so a seal cost more the deeper the history was, and at depth 1,024 needed 1.8 GiB.
`seal`, `merge` and `sync seal` now start from the nearest checkpoint (the snapshot every 64th block carries),
fold the at most 63 blocks after it, and compare each folded block's state root with the root that block signed.
What they still check below the checkpoint is what makes a history a history — every block and every patch is
present, of the right type and schema, decodes, has the right shape, and the lineage reaches its first block —
and the restoration of a deleted file is still checked against what was deleted. Measured on the RFC 139 corpus
(release build, alternating with 0.47.0's, three samples each, on a shared machine, at a 1-minute load of 1.0–2.8 when each step started):

| | 0.47.0 | now |
|---|---:|---:|
| one `seal` at depth 1,024 (an ordinary block) | 4.47 s, 1.8 GiB | 0.12 s, 30 MiB |
| the same, the last ordinary block before a checkpoint | 4.31 s, 1.8 GiB | 0.46 s, 29 MiB |
| the `seal` that writes a checkpoint, depth 1,024 | 6.13 s, 1.8 GiB | 1.80 s, 53 MiB |
| one `seal` at depth 256 (an ordinary block) | 0.64 s, 123 MiB | 0.07 s, 12 MiB |
| `sync seal --claims` of a 64-block catch-up at depth 1,024 | 254–280 s, 2.0 GiB | 17.9–18.5 s, 56–57 MiB |
| cumulative time to build a history to depth 1,024 | 1,947 s | 279 s |

The cost is not flat: past depth 1,024 the fold and the checkpoint write grow with the size of the tree (a seal at
depth 2,048 averaged 1.7 s; 0.47.0 was not built that deep). The output is unchanged: every block, signature, ref
and snapshot is byte-identical to what 0.47.0 writes for the same input, at every one of a 1,024-block history's 16
checkpoints and at seal, merge and sync seal on histories with renames, restorations and merge blocks.

**A checkpoint is now used only when an adopted maintainer signed it.** Deriving a signed block's state from a
snapshot is only as good as the snapshot, so a checkpoint is an anchor only if this repository's record of
replay-verified blocks lists it, its maintainer signature verifies against a key in the trust policy (`prikk trust
maintainer list`), its manifest validates, and it is at most 63 blocks back. Otherwise the command does the full
walk, as 0.47.0 did, and gives the same result. A block whose signer this repository has not adopted, or that lies
more than 63 blocks back, is passed over silently; a *recorded* checkpoint whose manifest fails validation, or whose
signature does not verify against an adopted key, is named on stderr ("the recorded snapshot of Block … was not
used as an anchor …; run `prikk verify`"). The same rule now governs the two commands that already started from a
recorded snapshot: `checkout --patch-materialize`, `--patch-materialize-delete` and `branch switch` start at a
snapshot only if it passes it (and only within 63 blocks of the tip), and `checkout --snapshot-materialize`
writes no provisional marker only if it does. Before, the record alone decided.

Two smaller consequences. `seal` no longer re-reads the content of a file that no current file refers to (a file
created and deleted below the checkpoint): a state root commits to blob ids, never content, and `prikk verify`
still checks every blob. And the checkpoint writer asks the object index whether a file's blob is stored instead
of reading and decoding it (a checkpoint seal at depth 1,024: 2.22 s → 1.80 s); a stored blob whose bytes are
damaged is therefore no longer stopped at a checkpoint seal, and `prikk verify` reports it as before.

This checkpoint-seal change touches no public Rust API on its own; see the `### Changed — breaking once` entry
above for what this release does break.

### Fixed — a write could still bury a crash state at the ref pointer index, trust keys, trust policy, author keys, the received index and each compacting container's generation log (RFC 163)

RFC 162 rule 1 ("never appends behind damage") was applied to the object index only. Every other appended file
still appended blind: a torn tail these six files' own readers already tolerated (the pointer index, as a
repairable tail; the other five, silently — `verify` says nothing about a tail on them at all, N7, still open)
became permanent damage the moment the next ordinary write landed behind it. **Confirmed in the released 0.47.0
binary** (the external architect's own reproduction, letter 015's assessment): `seal`, `branch create` and
`tag create` each exit 1 having already appended, after which `verify` fails for good and
`--repair-pointer-index-tail` is refused as interior damage (N1); `trust maintainer add` exits 1 having
appended, after which `seal` is refused too (N2); a crash inside `branch create`/`tag create` followed by a
`seal` of a different ref buries the torn ref-log record the same way (N3, ref log, not fixed this round — see
below). `compact` on a torn generation log appended its own new slot behind it, blind, the same way — found by
the dev team's own round-B report, and separately confirmed in the released 0.47.0 binary by the project's
architect (§9). Earlier releases were not independently checked this round.

- **The ref pointer index (N1) is fixed the same way the WAL already was**: `ensure_current_matches`, the
  compare-and-swap check every publication (`seal`, `branch create`, `tag create`, `merge`) already runs
  immediately before its own pointer-index append, now also refuses there on an unclean tail — no second read
  added. The refusal names `prikk doctor --repair-pointer-index-tail`, which already exists; after it, the same
  publication succeeds.
- **Trust keys, trust policy, author keys, and the received index (N2's burying half) are fixed the same
  way**, each riding a read its own write path already performs (`add_trusted_maintainer`'s and
  `remove_trusted_maintainer`'s shared current-key-id-list read; `check_author_key_conflict`'s own lookup) —
  except the received index, where the read moved into `bundle import`'s own pre-write phase (see below), a
  genuinely new one, measured (see Output changes) rather than assumed cheap. **Refuses only when the write
  would actually append**: re-adding a maintainer key already adopted under the same public key, removing one
  never adopted, or a commit by an author key id already recorded, appends nothing to the file in question and
  is unaffected by a tail on it. None of these four has a repair verb in 0.48.0: the refusal names the byte
  offset, and `docs/src/guide/troubleshooting.md` gets one entry per file for the manual way out (back the file
  up, truncate to the offset, run `verify`) plus one more for the four files' own **garbage-shaped** tails (100+
  zero or random bytes), which are damage under their pre-0.48.0 shape rule, not something this refusal covers,
  and which no command repairs. Repairs and a position-defined tail for these four files are 0.49.0, alongside a
  `verify` line for each (N7, with M4). **Not the same guarantee for every one of these four**, corrected after
  review: `trust maintainer add`/`remove` and `bundle import` write nothing at all to any file when they
  refuse; a commit by a new author key id does not — its own new blob and index-entry content is already
  written by the time the author-key check runs, the last thing a commit checks before the WAL append that
  would queue it (see Output changes).
- **A refused `bundle import` writes nothing at all, not only leaving the received index untouched.** The
  received-index guard first landed inside the low-level append itself, after the bundle's own objects and any
  author-key material were already durably written — the exact shape 0.44.0 closed for every other decision a
  refused import makes (GHSA-px5q-233r-6hq5). Moved to the same pre-write phase the author-key check already
  used, under the same lock, before the first object write. **The guard itself only ever refused on a torn
  tail, never on a damaged entry** (external review 016, N9): unlike the four sibling files, which refuse
  through a lookup that fails on any damaged entry, a write here used to resync past 100 or more zero or
  random bytes silently and append behind them, burying damage `verify` had already reported — now it refuses
  the same way the siblings do, with their own "has a damaged entry" message, no new output.
- **The ref log (N3) is out of this round's scope, and disclosed, not fixed** — it keeps its own positive
  truncation rule; a way to complete or withdraw an interrupted `branch create`/`tag create`, and `seal`
  refusing while another ref's publication is incomplete, are 0.49.0 work with F1. See the known limitations in
  `current-state.md`.
- **N6, disclosed:** RFC 162 rule 3 already means a damaged *last* WAL record (all its bytes present, checksum
  failed) is a tail, not damage, once nothing sound follows it — `verify` exits 0 and `doctor --repair-wal-tail`
  removes it, keeping the bytes. That output now says when what it removed includes one or more complete
  records, so a removed commit the user was told had succeeded is never silent about it (see Output changes,
  above). The witness that would tell a genuine crash apart from later damage to an already-durable record is
  0.49.0 work.
- **§9: each compacting container's own generation log (the ref pointer index, the received index, the trust
  policy container) is fixed the same way, one layer up.** `resolve_live_slot` already reads the generation log
  to pick the live slot; `compact` now also refuses there, before its first write — before the retired slot is
  truncated, not only before the new generation record — when the log ends in an unclean tail, no second read
  added. **Refuses only in `--execute` mode**: a `--plan-only` run writes nothing and is unaffected by a tail it
  will never write behind. None of the three has a repair verb in 0.48.0; the way out is the same manual
  truncate-then-`verify` as the four files above, and `troubleshooting.md` gets one entry for it. A repair verb
  and a `verify` line are 0.49.0, alongside N7's remainder.
  **Disclosed, not fixed: a garbage-shaped generation-log tail (100+ zero or random bytes) is damage under this
  file's own shape rule, not a tail this guard covers** — the same gap as the four N2 files, measured by the
  project's architect on `7354feb3` and confirmed on 0.47.0 as well. On the **ref pointer index's** generation
  log it is the most severe instance of this case in the product: every command that resolves a ref refuses
  (`status`, `log`, `branch list`, `seal`, `commit`, `verify`, `doctor`), and `doctor` repairs nothing. On the
  received-index and trust-policy generation logs, only `compact` is affected. A positional tail and repair
  verbs for all of RFC 163's files are 0.49.0 work.
- **A new shared check, `foundation::tail_guard`**, used at every one of the sites above: refuse before an
  append when the file does not end at its last sound record, naming the file, the byte offset, how many bytes
  follow, and the way out. Its addition is the reason `refs` and `trust` are newly declared coupling-graph hubs
  (`tools/release-policy/src/boundary/coupling.rs`'s own `DECLARED_HUBS`) — one shared check now called from
  every one of these sites, not a drifting copy at each.

## 0.47.0 — 2026-09-25

### Changed — a `commit` that edits earlier-edited text, and `merge-evidence`, no longer replay the whole history

A text file's content after an edit is an identity, not a stored object, so a command that needed such a
file's bytes replayed the lineage from the start: the incremental step of the baseline cache did it whenever
a commit's tip edited text an earlier block had edited (56–61 % of tips on RFC 139's corpus), `commit` did it
again for each file it edited, and `merge-evidence` did it once for the baseline and once for every edit on
either side. They now take that text from the nearest snapshot that this repository has verified by replay,
and carry it forward through the at most 63 blocks after it. The text is used only if its content id equals the
one the history names, so a wrong snapshot cannot change an answer; `commit`, `merge-evidence`, the queued-patch
fold and `diff` all use it. Measured on a 256-block history (release build, three interleaved runs each; the
`commit` figures from a quiet-machine re-measurement on 2026-09-24): a
`commit` at a tip that edits earlier-edited text 487 → 52 ms, the same `commit` editing that file 936 → 53 ms,
`merge-evidence` 4.02 s → 0.49 s with identical output. Peak memory is unchanged (about 12 MB), and a cold
`commit` with no cache is unchanged (0.52 s), because it still replays the whole history. If a verified
snapshot cannot supply a text (its manifest fails validation, or the text it yields fails its check) the command
still succeeds, by replaying in full, and now says so on stderr, naming the block, so that `prikk verify` can be
run.

The baseline cache is now also used when a command asks for the block it already holds — every `commit` after the
first between two `seal`s, and a `commit` after `worktree-status`, which each replayed the whole history and reset
the cache's step count. Such a request returns the cached state and counts as one of the cache's 64 uses, so the
independent full replay that guards against a corrupted cache still happens within 64 uses. Measured on the same
256-block history (release build, three interleaved runs, on a machine at load 2.5–4): the second and third `commit`
at one sealed tip 480 and 475 → 39 and 41 ms, `worktree-status` followed by a `commit` 507 → 44 ms; a `commit` after a
seal, and `worktree-status` itself, are unchanged.

Security note, added 2026-09-29: the entry below is security-relevant (memory exhaustion by an untrusted
artifact). No advisory.

### Fixed — a bundle or sync file over its size bound was read in full before being refused

`bundle import`, `bundle preview`, `bundle verify`, `sync compare`, `sync build` and `sync accept`
each read the whole input file into memory before comparing its size against the configured bound —
so the refusal came after the allocation it existed to prevent, and a file larger than available
memory was an out-of-memory kill rather than a clean refusal. Measured on 0.46.0: a sparse 1 GiB file
given to `bundle verify` peaked at 1,051,060 KB resident, then refused. All six now refuse on the open
file's own metadata before reading a byte, and again while streaming if a declared size turns out to
be a lie; peak memory for an oversized input now stays under 64 MiB regardless of the file's own size.
Every refusal now names the size found, the bound applied, where it came from, and how to change it —
it no longer says the input is "malformed" or "persisted data", since it may be neither, only larger
than this caller accepts.

### Added — a per-object bound on incoming bundles and sync exchange artifacts, and `prikk config`

`bundle import`, `bundle preview`, `bundle verify` and `sync accept` now also bound the size of any
*one* object inside an otherwise-accepted artifact, checked on its length prefix before that object's
bytes are copied or decoded. Default 256 MiB — the same as the existing total-artifact bound, so
nothing importing at today's defaults starts refusing — resolved from `--max-object-bytes N` on the
command, else the repository's own `incoming.max-object-bytes` (see below), else the default;
`bundle verify` has no repository, so only the flag and the default apply to it. The bound measures an
object's encoded size, which is its content plus a 69-byte header, so a file of exactly the bound refuses:
a file of N bytes needs a bound of at least N + 69. A repository's own
`commit` is not bounded by this or any size limit, by design.

`prikk config get|set|unset|list` is new: a small, durable, per-repository settings file at
`.prikk/config` (never the worktree, so nothing checked out or imported can set a value in it). One
key exists today, `incoming.max-object-bytes`; an unknown key, a duplicate key, or an invalid value
each refuse, naming the line, never a silent fall back to the default. See [Size bounds on incoming
artifacts](docs/src/reference/commands.md) for the full defaults table.

### Fixed — an explicit `--ref`/`--from` naming the current branch, unpublished, falsely refused

0.45.0 and 0.46.0 refused `ref heads/<branch> does not exist in this repository` when `--ref` (or
`diff`'s `--from`, naming the worktree's baseline) named the repository's own current branch and it had
never been sealed — the one state every *implicit* read already tolerated. `prikk worktree-status --ref`,
`log --ref`, `tree --ref`, `cat --path … --ref`, `diff --from` and `checkout --plan-only --ref` all
answer for the current branch as leaving `--ref`/`--from` off does now, published or not; a
consumer that resolves its own default and always passes it explicitly was affected on every one of these
commands. One difference remains on purpose, in `diff` only: with a queued, unsealed `commit` and no
seal yet, bare `diff` folds the queue onto the empty state (a queued file reads as unchanged), while
`diff --from heads/main` compares against the empty state exactly (the same file reads as `added`). Every other absent ref, and the current branch named as one side of `diff --from … --to …`,
still refuses exactly as before.

### Added — `branch list` names an unpublished current branch

Before its first `seal`, a repository's current branch had no published history and so was invisible
in `branch list` — a fresh repository printed `no branches` with no way to tell which branch that
silence was about. Prose now prints one additional line below the table (or `no branches`):
`current branch heads/main has no published history yet; the first \`prikk seal\` publishes it` — not
a row, and never parseable as one. `--format json` carries the same fact as a new, nullable,
top-level `branch-list-v1` field, `"unpublished_current_branch"`: the branch's name, or `null` once it
has been sealed. `branches[]` and `received[]` are unchanged — membership there still means "has a
published `RefState`."

### Fixed — `branch switch <the current branch>` falsely claimed it did not exist

Before its first `seal`, switching to the branch you were already on refused with `heads/main does not
exist; run \`prikk branch create heads/main\` first` — the same class of defect as the round above,
in `branch switch`'s own separate refusal path rather than the shared resolver. It now says the branch
is already current and, when unpublished, that the first `seal` publishes it; every other absent or
closed target still refuses exactly as before.

### Changed — a queued patch's node-addressed operations now resolve their paths

`prikk show <queued-patch-id>` previously reported `unresolved_node_id` for every `edit-text`,
`change-perm` and `replace-binary` operation, in prose and in `show-report-v1`, because a queued (not
yet sealed) patch had no block to resolve against. It now resolves those paths from the folded
baseline — the sealed tip with the queue folded on top, truncated at that patch — the same state
`commit` and `worktree-status` already derive, so a patch renders identically before and after
`seal`. A consumer that keyed on `unresolved_node_id`'s presence to tell a queued node-addressed
operation apart from a resolved one needs to know: a block's own output, and a bare *sealed* patch
id's, are unchanged.

### Changed — breaking once for Rust callers

- `BundleImportOptions` and `AcceptOptions` each gain a public `max_object_bytes` field, and a
  `with_max_object_bytes` builder. A struct literal outside `prikk-store` that lists their fields stops
  compiling; start from `default_limits()` instead.
- `diff_worktree_reporting_anchor`'s third parameter is now a `WorktreeDiffFrom` (`Implicit`,
  `Point(&Point)` and `UnpublishedCurrentBranch`; the enum is `#[non_exhaustive]`) where it was
  `Option<&Point>`: `None` becomes `WorktreeDiffFrom::Implicit` and `Some(point)` becomes
  `WorktreeDiffFrom::Point(point)`.
- `PrikkError` (already `#[non_exhaustive]`) gains `ObjectOverBound { declared_bytes, bound_bytes }`.
- New: `DEFAULT_BUNDLE_MAX_OBJECT_BYTES`, `DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_BYTES`,
  `take_anchor_fallbacks`, `is_unpublished_local_branch` and `WorktreeDiffFrom`. `SnapshotAnchorFallback`
  keeps its path.
- Nothing is removed from the root exports.

## 0.46.0 — 2026-09-22

### Added — `prikk diff`: what changed, between two points or against the worktree

`prikk diff [--from <ref|block-id>] [--to <ref|block-id>] [--path <p>]... [--format json]` shows what changed
between two states, with the content of every text change as unified hunks (3 lines of context; a last line without
a newline is marked as `diff -u` marks it, so `patch` applies the output). A state is a ref (a received ref is read,
not adopted), a bare block id, or the worktree (RFC 153).

- **Three shapes.** `--from A --to B` compares two points. A bare `prikk diff` compares the current branch's tip
  with the worktree — **exactly what `commit` would author**, so `commit` then `diff` is empty again — and `--from
  A` alone compares `A` with the worktree. A lone `--to` is a usage error.
- **The worktree side is `commit`'s own view, and writes nothing.** A new file is `added`, with its content: there
  is no `untracked` list (`worktree-status`'s *untracked* is `added` here). `.prikkignore`d paths never appear, and
  an ignore rule cannot hide a tracked path. The left side of a bare diff carries the queued (unsealed) commits,
  and the report says how many. A fresh repository's left side is the empty state, so every file is `added`, exit
  `0`. A path `commit` refuses — a symlink, a name that is not a safe path, a text file that stopped being UTF-8 —
  is named once under `unsupported_paths` with `commit`'s own refusal and no content. It takes no lock and writes
  nothing under `.prikk/`, not even the rebuildable baseline cache; it works while another process holds the
  active lock and while the worktree is provisional.
- **Statuses:** `added`, `deleted`, `modified`, `renamed`, `mode`, `binary` (and `symlink`, in the schema and not
  produced). A rename is reported **only where it is declared** (`prikk mv`, or history's `RenamePath`), never
  inferred from similar content; a chain `a → b → c` is one `renamed` entry, and a file deleted and created again
  is never `renamed`. `--path` (repeatable, exact) filters the output and selects a rename by either path.
- **Binary content is never printed:** a binary entry shows sizes and ids, and names `prikk cat` (with the block
  each side resolved to) for reading either side — except a bare diff's left side with unsealed commits queued,
  which is a state no block names, so it names the queue instead of a command that would read the wrong bytes.
- **The line diff is shortest within a work bound.** It is a shortest edit script over lines, deterministic, with
  no dependency; above **45,000,000 search steps** per file — a count of work done, never time, so the same inputs
  give the same output on every machine — it stops and shows the unresolved region as deleted and re-added. The
  hunks are then larger, and they still apply byte for byte. **Every entry says which:** a `minimal` boolean in
  JSON, and a note line in the prose.
- **A missing or non-recomputing blob, or an unsupported operation, in either history fails the whole call**, as
  for `tree` and `cat` (RFC 157 §5a).
- **`--format json` is the new `diff-report-v1`:** `from` and `to` (`point` as named, `target_block_id` — the
  block, `"worktree"`, or `null` for an unpublished branch — and `queued_patches` on a bare diff's left side),
  `entries[]` (`path`, `status`, `from_path` for a rename, `from`/`to` sides as in `tree-listing-v1`, `minimal`,
  `hunks[]`) and `unsupported_paths[]` (`path`, `refusal`; always empty between two points).
- **For Rust callers:** new `diff_points_reporting_anchor`, `diff_worktree_reporting_anchor`, `DiffReport`,
  `DiffEntry`, `DiffPoint`, `DiffStatus`, `UnsupportedPath` and `WORKTREE_POINT`.

### Added — `prikk cat`: one file's bytes at a point

`prikk cat --path <p> [--ref <ref|block-id>] [--output <file> [--force]] [--max-bytes <N>] [--format json]` writes
the bytes of one file at a point — text or binary — to stdout or to a file (RFC 157 §4). It is the one command whose
job is content bytes.

- **All or nothing:** the content is resolved in full before one byte is written, so any refusal writes nothing.
- **`--max-bytes <N>`** refuses content larger than N, naming the size and the bound, with no file and no stdout
  bytes. **It bounds what is written, exactly and all or nothing; it does not bound memory.** `cat` reads through
  the same replay as `checkout --patch-plan`, which holds every file's content while it builds the tree, so peak
  memory is that replay's own cost whatever the bound is. A caller bounding hostile input gets a bound on the
  output, not on the process.
- **`--output`** refuses an existing file without `--force` and any path inside `.prikk/`; it writes a temporary
  sibling and renames it into place, so a failed or interrupted write leaves the destination untouched.
- **Binary content refuses a terminal**, naming `--output`, and writes nothing; text is written. Redirected or piped
  stdout is not a terminal.
- **A path absent at the point, or a directory prefix**, refuses with `path <p> does not exist at <point>`.
- **`--format json` is the new `path-content-v1`:** `point`, `target_block_id`, and the same entry fields
  `tree-listing-v1` carries (`path`, `kind`, `encoding`, `mode`, `size`, `content_id` for binary only) — **no bytes**,
  computed by the same code as `tree`, so the two cannot disagree.
- **A missing or non-recomputing blob fails the whole call**, for `cat` and `tree` alike: there is no entry-level
  `unavailable` state and no partial listing (RFC 157 §5a).
- **For Rust callers:** new `read_path_at_point_reporting_anchor` and `PathContent`.

### Added — `prikk tree`: the files at a point

`prikk tree [path] [--ref <ref|block-id>] [--prefix <p>] [--format json]` lists every file present at a point
— a ref, including a received one, or a bare block id — in canonical path order, with its mode, its exact size
and whether it is text or binary, by the same classification `checkout --patch-plan --format json
--content-path` reports (RFC 157 §3). No directory entries are listed.

- **`--format json` is the new `tree-listing-v1`:** `point` as given, `target_block_id`, `prefix`, and per
  entry `path`, `kind` (`file`), `encoding` (`text`/`binary`), `mode` (the full mode, `33188`), `size`, and
  `content_id` for a binary file only.
- **On Windows, files committed there read `mode` `33188` (`100644`)**: Windows has no executable bit, so prikk
  records none. History committed on Linux or macOS keeps `33261` (`100755`) for its executables, and `tree`
  shows every recorded mode on every platform.
- `--prefix` matches whole path components; the replay is whole-tree either way.
- Without `--ref`, the current branch; an unpublished current branch lists nothing with exit 0, and an
  explicit absent ref refuses.
- An operation replay does not support fails the whole call; there is no partial listing.
- **For Rust callers:** new `list_tree_at_point_reporting_anchor`, `unpublished_branch_tree_listing`,
  `parse_tree_prefix`, `TreeListing`, `PointEntry`, `PointEntryKind` and `PointEntryEncoding`.

### Added — a point can be a bare block id in checkout's read-only modes

`checkout --plan-only`, `--snapshot-plan`, `--patch-plan` (with and without `--content-path`, prose and JSON)
and `--patch-delete-plan` accept `--ref <block-id>`: a bare block id, 64 lowercase hex characters, as `log`
prints it. Any block the repository holds resolves, whether or not a ref reaches it, including an older block
on a branch, so two blocks on one ref can now be compared. A block id replays exactly as a ref naming the same
block, from the same checkpoint.

- **Refusals.** A block id the repository does not hold is `precondition not met: block <id> is not in this
  repository`; an id naming another object type is `precondition not met: object <id> is a patch, not a
  block` (naming the type), both exit 1. The modes that write the worktree (`--snapshot-materialize`,
  `--patch-materialize`, `--patch-materialize-delete`) refuse a block id with `precondition not met:
  checkout <mode> writes the worktree, which needs a branch: …`, writing nothing.
- **A `--ref` value that is neither a ref name (`heads/…`, `tags/…`, `remotes/…`) nor a block id is now a
  usage error, exit 2**, in every `checkout` mode. Before, `--ref main` or a truncated id answered `integrity
  error: ref <value> is not published`, exit 1.
- **For consumers reading JSON:** `patch-plan-content-v1`'s `ref` holds the value exactly as given, which may
  now be a block id; `target_block_id` is unchanged. **No new schema version**: the value space of `ref`
  widens.
- **For consumers reading prose:** the header line is `block: <id>` for a block id, and `ref: <name>`
  otherwise, unchanged. `--plan-only` prints `ref-state: <none>` for a block id.
- **For Rust callers:** new `resolve_point`, `Point`, `PointKind`, `is_bare_block_id`, `is_point_name`,
  `refuse_block_point_for_worktree_write`, and point-taking `prepare_checkout_plan_at_point`,
  `prepare_snapshot_checkout_plan_at_point`, `prepare_patch_replay_plan_at_point_reporting_anchor`,
  `prepare_patch_plan_content_report_at_point_reporting_anchor` and
  `plan_patch_checkout_deletions_at_point_reporting_anchor`. `materialize_patch_checkout*` and
  `materialize_snapshot_checkout` refuse a bare block id as a `Precondition` before anything else.

### Changed — a damaged ref is an integrity error in every checkout read-only mode

A local ref whose pointer is missing while its log still holds history is damage. `checkout --plan-only --ref <ref>`
on one now exits 1 with `integrity error: ref <ref> is not published`, where it exited 0 with a plan reading
`ref-state: <not published>`. `checkout --snapshot-plan --ref <ref>` now says the same, where it said the ref's
target `is not a checkpoint` and named a `--patch-plan` route that fails on that ref too. `--patch-plan` and
`--patch-delete-plan` already answered this way. A ref that was never published is unchanged: `ref <ref> does not
exist in this repository`.

### Changed — merge-evidence, merge-plan and merge resolve a block the way checkout does

`merge-evidence` and `merge-plan` resolve `--left-block` and `--right-block`, and their `--left-ref`/`--right-ref`,
through the same resolver as `checkout`, and `merge-evidence`, `merge-plan` and `merge` check `--baseline-block`
with its block check. A block id the repository does not hold is now `precondition not met: block <id> is not in this
repository` (was `integrity error: missing Block <id>`), and an id naming another object is `precondition not met:
object <id> is a patch, not a block`, naming its type (was `object type mismatch: expected block, got patch`). Both
exit 1, as before. A block missing from history *below* the baseline, found by walking its parents, is damage and
still reports `integrity error`.

## 0.45.0 — 2026-09-17

### Changed — repository format 7; breaking once, and the upgrade is explicit

New repositories are created at **format 7**: format 6 plus one rule, that an object id may hold several
records, the last authoritative. A repository created by 0.44.0 or earlier stays at format 6, opens and
works as before, and moves to format 7 in place with the new `prikk format upgrade` — which refuses,
changing nothing, unless `prikk verify` would pass, and rewrites only the `FORMAT` marker. **prikk 0.44.0
and earlier refuse a format-7 repository at open**, so upgrade only once every prikk that opens the
repository is newer. There is no downgrade. A format refusal now names the version it read (0.44.0 said
`unsupported format version: 0` for any marker it did not know).

### Changed — refusal classes for absent and received refs, and a path with no repository

Refusals about a ref that is not there, or is received, now say so, in one class and one wording.

- **An absent ref given to a command that reads it** is `precondition not met: ref <name> does not exist in
  this repository`, exit 1, plus a sentence naming `remotes/<name>` when it exists. Before, the same fact was
  `integrity error: ref <name> is not published` (`checkout`, `inverse-plan`, `rollback-preview`,
  `merge-evidence`, `merge-plan`, `merge`), `invalid name: ref <name> is not published` (`rollback-draft`),
  `integrity error: ref <name> does not exist, nothing to export` (`bundle export`), `--from/--target ref
  <name> does not resolve to a published ref` (`branch create`, `tag create`), `branch <name> does not
  exist` (`branch close`), and for `checkout --snapshot-plan`/`--snapshot-materialize` a false "not a
  checkpoint".
- **`log --ref <absent>` and `worktree-status --ref <absent>` now refuse (exit 1)**, prose and JSON. `log`
  reported an empty history with exit 0, and `worktree-status` reported changes. Without `--ref`, a fresh
  repository's unpublished current branch answers exactly as before, in `log`, `worktree-status` and
  `checkout --plan-only`.
- **Every other `checkout` mode without `--ref` in a fresh repository** now says `ref heads/main does not exist
  in this repository`. It already refused: `--patch-plan`, `--patch-materialize`, `--patch-delete-plan` and
  `--patch-materialize-delete` with `integrity error: ref heads/main is not published`, and `--snapshot-plan`
  and `--snapshot-materialize` with a false "not a checkpoint".
- **A received ref given to `checkout`, `inverse-plan`, `rollback-preview`, `bundle export`, `branch create
  --from` or `tag create --target`** is `precondition not met: <name> is a received ref, and this command
  does not accept received refs`, naming the commands that read one. Before, it was "not published", "does
  not exist", or "not a checkpoint".
- **`rollback-draft-verify`** resolves the ref before judging the active WAL.
- **A path with no repository** is `precondition not met: no prikk repository at <path>` in every command,
  where it was `i/o error: No such file or directory (os error 2)`. A real I/O failure inside a repository is
  still `i/o error:`.
- **Unchanged:** `sync have`, `sync build` and `bundle preview` on an absent ref; `log`, `merge --from`,
  `merge-evidence`, `merge-plan` and `bundle preview` on a received ref; and every `invalid name: ref
  namespace is reserved` refusal.

**For consumers matching on text:** the `integrity error:` and `invalid name:` prefixes above become
`precondition not met:`.

**For Rust callers:** `prikk_store::require_existing_ref` and `ReceivedRefs` are new.

### Added — merge accepts branches containing renames

`prikk merge`, `merge-evidence` and `merge-plan` now judge a side containing a rename (`prikk mv`) instead of
refusing it as `unsupported_operation`. A rename merges beside other changes, including an edit of the renamed
file on the other side, which lands on the renamed file; merging in either direction gives the same tree. A
swap of two files made in one commit merges only when the other side changes nothing; beside any change on the
other side it is refused as `unsupported_operation`.

Still refused, as a conflict: the same rename on both sides, one file renamed to two paths, two files renamed
onto one path, and a rename on one side against a delete of that file on the other. A rename onto a path only
the other side frees, and a swap or chain split across sides or commits, cannot be replayed and is refused.

**For consumers reading the reason code:** `unsupported_operation` no longer means "a rename is present". It
now names a symlink create or delete, or, rarely, a pair classified independent whose replay disagrees.
Symlinks are still not merged.

### Changed — new keys get distinct default key ids; existing keys keep theirs

A key made by `prikk setup` or `prikk key generate --out` now has its own key id: `ed25519-` and the first
16 hex characters of its public key, for example `ed25519-296c6e77232ffa57`. The id is written beside the
seed, as `author.key-id` / `maintainer.key-id` in the key directory or `<seed path>.key-id`. It is
role-neutral: one seed has one id, whichever role uses it. Until now every installation signed as `author`
and sealed as `maintainer`, so two installations could not exchange history at all: one key id binds to one
public key.

- **Existing keys keep their ids.** A seed with no key-id file still signs as `author` / `maintainer`, and
  its repositories keep committing, sealing and verifying. `setup` reusing such a key prints a note saying
  the id is the shared legacy default, and how to use a distinct one.
- **One resolution everywhere.** `PRIKK_<ROLE>_KEY_ID` if set, else the key-id file, else the legacy role
  word, for `commit`, `seal`, every other signer, `setup` and `key status`.
- **A key-id file must belong to its seed.** One that does not hold the id derived from the seed in use is
  refused for signing. `key status` reports `usable: false` with `reason: key-id-file-mismatch`, naming the
  file and both ids.
- **`key status`:** `key_id_source` gains the value `key-file`, additive within `key-status-v1`.
- **`setup`** prints each key's id instead of `export PRIKK_<ROLE>_KEY_ID=...` for a seed it created.
- **`key generate --out`** prints the id and uses it in its next steps.
- **Refusal before writing:** both write paths refuse if either the seed or its key-id file already exists,
  writing neither.
- **The key-id file is written before the seed**, so an interrupted write leaves a key-id file with no seed.
  That state refuses to sign ("no seed at …") rather than leaving a seed silently on the legacy id.
- **`key generate` without `--out`** prints the derived id and uses it in its trust line. It recommends
  `--out`, and says that saving by hand needs both the seed and its `<role>.key-id` file.

### Fixed — `setup` ignored `PRIKK_MAINTAINER_KEY_ID`

`setup` always adopted the maintainer key under `maintainer`, whatever the variable said. It now adopts
under the id every signer resolves, and prints it.

### Fixed — two key-id refusals gave advice that could not work

- **`trust maintainer add` on an id already adopted with another key** said to adopt the new key under a
  different id. That matches none of that maintainer's blocks, because the id travels in every signature.
  It now says the other maintainer must sign under a distinct id, from a key made by
  `prikk key generate --out` or with `PRIKK_MAINTAINER_KEY_ID`, and names the `trust maintainer add` that
  follows.
- **The AUTHOR key conflict under the legacy id `author`**, at `commit`, `bundle import` and `sync
  accept`, and `verify`'s conflicting-material finding, called it a key-rotation attempt. It now says both
  installations use the legacy default, that history already signed under `author` by the other key
  cannot enter the repository, and that new history signed under a distinct id commits and imports. Any
  other id keeps the rotation wording.

### Changed — one object may carry several signers

Signatures are not part of an object's id, so two signers of the same content produce the same id. Until
now a repository held one signed copy of each id, and the first copy to arrive kept every other signer's
from being stored — the limitation advisory GHSA-px5q-233r-6hq5 names. In a format-7 repository another
signer's copy now merges: the stored object keeps one superseding record carrying both signature sets, in
either order of arrival. This is the collaboration case `docs/src/guide/sync.md` documented as a refusal:
a receiver that seals a sender's patches and then imports the sender's bundle of that ref (or imports
first and seals afterwards) now holds one block carrying both maintainers' signatures.

What joins a stored object is checked first. `bundle import` and `sync accept` verify every incoming
signature, and refuse the whole import or exchange — writing nothing — if one fails. A MAINTAINER
signature is kept only when this repository has adopted its key; otherwise it is dropped and named on a
`signature not stored:` line. An AUTHOR signature needs recorded or carried key material, under unchanged
trust-on-first-use binding. Both commands print `objects gaining signatures: N` when any merged. A copy
whose payload differs under the same id is still refused as corruption, and a format-6 repository still
refuses any second copy, naming `prikk format upgrade`.

**At most 4 counted signatures per object** (`MAX_COUNTED_SIGNATURES_PER_OBJECT`, new): `bundle import` and
`sync accept` refuse — the whole operation, nothing written — any object they would store, new or already
held, carrying more. A MAINTAINER signature by an adopted key that verifies does not count. Local writers
never check the limit, but their own AUTHOR signatures count toward it.

Security note, added 2026-09-29: the entry below is security-relevant (a second signature that did not
verify went unreported). No advisory.

### Fixed — `verify` checked only the first signature of a role

`verify` checked a patch's first AUTHOR signature and a publication object's first adopted MAINTAINER
signature, so a second one that did not verify went unnoticed. Every signature of the role is now checked,
and so are those `sync accept`, recognition claims, received tags and rollback drafts read. A MAINTAINER
signature by an adopted key that does not verify is reported as
`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`. `bundle export` and `sync build` now carry every AUTHOR
signer's key material, not only the first signer's.

### Added — `prikk format upgrade` and `author_key_ids`

- `prikk format upgrade [path]` moves a format-6 repository to format 7, as above.
- `prikk show --format json` reports `author_key_ids` on a rename — every AUTHOR signer, in canonical
  order (key id bytes) — additive within `show-report-v1`. `author_key_id` keeps its meaning, the first
  signer in that order. Prose names every signer when there are several.

### Changed — breaking once for Rust callers

- `RepositoryFormat` gains `V7`, and the methods `number` and `holds_several_records_per_id`.
- `BundleImportReport` and `AcceptReport` are now `#[non_exhaustive]` and gain `merged_object_count` and
  `dropped_signatures` (`DroppedSignature`, `DroppedSignatureReason`, both new).
- `ShowOperationContent::RenamePath` gains `author_key_ids`.
- `RepositoryLayout::new` and `RepositoryLayout::open` on a path with no `.prikk` return
  `PrikkError::Precondition` (`no prikk repository at <path>`), where they returned `PrikkError::Io`. The
  absent-ref and received-ref refusals above change class the same way for library callers.
- New: `upgrade_repository_format` and `FormatUpgradeOutcome`; `MAX_COUNTED_SIGNATURES_PER_OBJECT`;
  `require_existing_ref` and `ReceivedRefs`.
- Nothing is removed from the root exports.

## 0.44.0 — 2026-09-16

Security note, added 2026-09-29: the first `### Fixed` entry below is the fix for GHSA-px5q-233r-6hq5.

### Fixed — a refused `bundle import` or `sync accept` now changes nothing

`bundle import` refused a bundle carrying an author key id the repository already binds to a different key — but
only after writing the bundle's objects, so a repository that had been healthy failed `prikk verify` from then on.
Every check that can refuse an import or an exchange now runs before the first write, under the lock that records
author keys, and `sync accept` follows the same order. A refused import or exchange leaves the repository byte for
byte as it was. A bundle or exchange artifact carrying one object id twice with different envelopes is now refused
as malformed, by `bundle verify` too. Affected: 0.23.0 through 0.43.0. A repository already affected keeps those
objects; nothing was lost and no ref moved.

### Fixed — `worktree-status` hung when a declared move's destination was a FIFO

Since 0.43.0, `worktree-status` compared a declared destination's content with the moved file's by reading
it, whatever kind of entry stood there. A FIFO at the destination made that read wait for a writer that
never came, so the command never returned. A destination that is not a regular file is now never opened.
`commit` was not affected: it refuses over such a path before resolving any declaration.

### Fixed — a directory at a declared destination read as a rename, then as ignored (stikk letter 014)

After `prikk mv a.txt b.txt`, replacing `b.txt` with a directory made `worktree-status` report `rename`,
while `commit` recorded a deletion and said *"destination is ignored"* — about a directory no
`.prikkignore` rule excluded. Both commands now decide presence by the one classification `commit`'s
worktree walk uses: a directory at the destination resolves `deletion`, and `commit` says *"destination is
a directory; recorded as a deletion, not a rename"*. `deletion-ignored` is reported only when `.prikkignore`
actually excludes the destination. What `commit` authors is unchanged. Reported by the stikk project in
letter 014.

### Changed — `content_changed` and `mode_changed` are `null` for a destination that is not a file

For a declaration that resolves `rename`, `worktree-status --format json` now reports `content_changed`
and `mode_changed` as `null` when the destination is a symlink, FIFO or socket, where it reported `false`
(or, for a symlink, compared the link's target). Such a destination is never opened, and `commit` refuses
over that path. `deletion` now also covers a directory standing at the destination; no new resolution
value was added.

### Changed — breaking once for Rust callers: declaration resolutions

- `DeclarationResolution::Rename`'s `content_changed` and `mode_changed` are `Option<bool>`, `None` for a
  destination that is not a regular file.
- `DeclarationResolution` gains `DeletionDirectory` (reported as `deletion`); it was already
  `#[non_exhaustive]`.
- `DeclarationDisclosureReason` gains `DestinationIsDirectory` and is now `#[non_exhaustive]`, so the next
  reason is not a break.

## 0.43.0 — 2026-09-16

### Added — sealed snapshots: a checkpoint every 64 blocks makes deep history cheaper to check out

`seal`, `merge` and `sync seal` now write a **checkpoint** at a ref's first block and at every 64th block
after it: the block carries a snapshot of its own state — a manifest Blob, plus the content Blobs of any
text files whose content had only ever arrived as edits. No command's output changes.

- **Faster at depth.** `checkout --patch-materialize`, `--patch-materialize-delete` and `branch switch`
  start at the nearest snapshot this repository has replay-verified instead of at genesis, and the
  read-only reports (`checkout --patch-plan`, `--patch-delete-plan`, `bundle preview`) at the nearest valid
  one. On the RFC 139 corpus at depth 256, median of three samples: `--patch-materialize` 13.4 s → 4.0 s,
  `branch switch` 13.7 s → 4.0 s. Both stop growing with depth past about 128 blocks.
- **What it costs.** One checkpoint adds 1,458 bytes to a 64-block repository, which is 0.2 % more than the
  same history sealed without checkpoints; four checkpoints make a 256-block repository 44 % larger than
  the same history without them (1,356,017 bytes, or 31 % of the repository that has them). Almost all of
  it is stored text content. See the data model reference.
- **Bundles carry them.** A bundle's object count includes each checkpoint's manifest and the content Blobs
  it stores — a one-block bundle is 5 objects where it was 4.
- **`show` reports content a checkpoint stored**, where it printed `<unavailable blob …>` before.
- `prikk verify` checks every snapshot and never replays less because one exists (below).

### Added — `verify` checks every snapshot against the block that carries it

A block that carries a snapshot is now checked by `prikk verify`: its manifest must decode, recompute
to the block's own state root, and every content blob it names must be present. A failure is an
integrity finding in the objects stage, naming the block. Replay verification is unchanged: `verify`
never reads a snapshot in place of replaying history.

### Added — a worktree written from a snapshot is provisional until `prikk verify`

`checkout --snapshot-materialize` now records the ref and snapshot block it wrote from before its first
write. While that marker is set, `status` prints `provisional worktree: materialized from the snapshot of
<block> on <ref>; not replay-verified — run prikk verify` (and `status --format json` carries
`provisional_worktree`), and `doctor` lists `PRIKK-DOCTOR-PROVISIONAL-WORKTREE`. `prikk verify` clears it
when it finds nothing about objects, the WAL, refs or block state; a publication-trust finding alone does
not keep it. A snapshot proves only that its files match the block's signed state root, not that replaying
history produces them.

### Changed — commands that derive history refuse while the worktree is provisional

While the marker above is set, `commit`, `mv`, `seal`, `merge`, `sync accept`, `sync seal`,
`rollback-draft --append-inverse` and `branch switch` fail with ``precondition not met: the worktree was
materialized from the snapshot of Block <block> on <ref> and is not replay-verified; run `prikk verify` …``
and write nothing. `checkout --snapshot-materialize` also now takes the active lock, so it refuses with
`lock conflict` while another writer holds it.

### Fixed — a contradicted rename declaration named advice that looped (stikk letter 013)

When `prikk mv` had declared a move and the worktree was then put back with a shell `mv`, `commit`
refused with *"Run `prikk mv` again, or move `<new>` back to `<old>` to clear the declaration"* — and
moving it back with a shell `mv` is the state the worktree was already in, so following that half of the
advice produced the same refusal again. Each refusal now names commands that were measured
to work from the state the worktree is actually in: `prikk mv <new> <old>` to drop the declaration, or
`prikk mv <old> <new>` to make the move again. Where both paths exist, `prikk mv` itself refuses until
one copy is set aside, and the message says so and which copy to remove for each outcome. A test runs
every command each refusal names, in the state that produced it. Reported by the stikk project in
letter 013.

### Added — every live rename declaration says what the commit will do with it (stikk letter 013)

`worktree-status` listed live declarations with no verdict, so a front-end could show a pending rename
while `commit` was going to refuse. Each declaration now carries its resolution, from the same
classifier `commit` obeys:

- prose: `  old.txt -> new.txt [rename] (content also changes)`, or `[refused: <commit's own message>]`,
  plus a `refused declarations: N` line;
- `--format json`: `resolution` (`rename`, `deletion`, `deletion-ignored`, `never-tracked`, `refused`),
  `refusal`, `content_changed` and `mode_changed` on each declaration, and a top-level
  `refused_declaration_count`.

`refused_count` still counts paths only. **A refused declaration can sit in a `clean` worktree** — a
declared move undone with a shell `mv` matches the baseline byte for byte while `commit` refuses — and
`refused_declaration_count` is where that is now visible. The fields are additive within
`worktree-status-report-v1`: against 0.42.0's document for the same repository, the only differences are
the new keys.

### Changed — breaking once for Rust callers: `WorktreeStatusReport.declarations`

`declarations` is now `Vec<DeclarationOutcome>` rather than `Vec<RenameDeclaration>`; each element keeps
`old_path` and `new_path` and adds `resolution`. `DeclarationOutcome` and `DeclarationResolution` are
exported from `prikk-store`, and `WorktreeStatusReport::refused_declaration_count()` is new. The CLI
output is additive; this affects only Rust callers reading the report type.

### Fixed — a refused checkout writes nothing and no longer blocks `commit` (stikk letter 012)

`checkout --patch-materialize`, `--patch-materialize-delete` and `--snapshot-materialize` now check every
file before writing any. A conflict refuses the whole checkout with nothing written and neither the
interrupted-checkout marker nor the provisional marker set, so `commit` keeps working. Before, every file
ahead of the first conflict was written, the marker stayed set, and `commit` refused with a route that
refused again. Reported by the stikk project in letter 012.

### Changed — checkout refusals are preconditions that name every path (stikk letter 012)

- `refusing to overwrite existing file with different content` (`integrity error:`, first path only)
  became `precondition not met: refusing to materialize: <n> path(s) in the way: <path> (<why>), …`.
- `refusing checkout deletion because <n> candidate(s) are unsafe` is a `precondition not met:` naming
  each path and why.
- `commit`'s `worktree materialization was interrupted` is a `precondition not met:` naming two routes
  that clear it: `prikk checkout --patch-materialize --ref <the current branch>` or
  `prikk branch switch <the current branch>`.
- A file that changes during a checkout refuses as `precondition not met: <path> changed during the
  checkout, …`. `materialization target escaped repository root` stays an `integrity error:`.

### Added — `status` and `doctor` report a checkout that stopped part-way (stikk letter 012)

`prikk status` prints `interrupted materialization: …` with both routes for the current branch;
`status --format json` gains `interrupted_materialization` (`{"routes": [...]}`, or `null`), additive
within `status-report-v1`; `prikk doctor` warns `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`. After the fix
above only a crash or a change during a checkout sets it, and a repository already stuck by the old
behaviour finds its way out here.

### Changed — `bundle import`'s note says what the import gave, not a route that refuses

`bundle import` ended its output with *"run `trust maintainer add` to trust the sealing key, then `merge`
to incorporate this history"*. `merge` refuses in a fresh repository (`ref heads/main is not published`),
and no command turns a received ref into a local branch today. The note now names what the import gave:
the received history at `remotes/<ref>`, readable with `prikk log --ref remotes/<ref>` and `prikk show`,
and checked by `prikk verify` once the sealing key is trusted.

### Changed — breaking once for Rust callers: the snapshot manifest is v2

`SnapshotManifest` now carries `entries: Vec<StateRootEntry>` — the Block's own state entries, exactly as
its state root hashes them — where it carried `files: Vec<SnapshotEntry>`, and `SnapshotEntry` is gone.
Repositories are unaffected: no released version ever wrote a snapshot Blob, so no `PRIKK-SNAPSHOT-MANIFEST-v1`
exists to read. This affects only Rust callers of `prikk-store`.

### Changed — breaking once for Rust callers: `SnapshotMaterializationReport` is `#[non_exhaustive]`

`prikk_store::SnapshotMaterializationReport`, which gained `provisional` in this release, is now
`#[non_exhaustive]`: code outside `prikk-store` can read its fields but can no longer build it with a
struct literal or match it exhaustively. The other report types this release added or extended —
`BranchSwitchReport` (`anchor_fallback`), `SnapshotAnchorFallback` and `ProvisionalWorktree` — already
were. The CLI's output is unchanged.

### Changed — `--snapshot-materialize` of a replay-verified block no longer marks the worktree

`checkout --snapshot-materialize` writes no provisional marker when this repository has already confirmed
the target block by replay (`seal`, `merge`, `sync seal` or `prikk verify`), and prints `provisional: no`;
otherwise it prints `provisional: yes` and marks the worktree as before. The confirmed block ids are kept
in `.prikk/cache/replay-verified-blocks.v1`, a cache that is always safe to delete.
`checkout --patch-materialize`, `--patch-materialize-delete` and `branch switch` now start at such a
block's snapshot instead of genesis; their output is unchanged.

### Changed — a stale lifecycle cache no longer keeps the provisional marker

`prikk verify` now clears the provisional-worktree marker even when it reports a lifecycle-cache
divergence: that cache is rebuildable, and verify's own replay decides block state.

### Fixed — exporting or syncing a history that deletes a file it edited earlier

`bundle export` and `sync build` refused any history that deleted a text file whose content had only ever
arrived as edits, with `integrity error: missing blob object: <id>`. An edit carries a span rather than
the whole file, so nothing had stored the content the deletion names, while both exporters required it.
Every release since 0.28.0 refused such a history; `prikk verify` passed on the same repository. Both
exporters now derive that content by replaying the history and carry it, checked against the id the
deletion names. Receivers are unchanged, and a bundle from this release still imports into 0.42.0.

### Fixed — sealing the inverse of such a deletion

`rollback-draft --append-inverse` followed by `seal` failed with `integrity error: lifecycle replay: blob
<id> required for a state effect is missing`, because the inverse re-creates the deleted file from the
content nothing had stored. `seal` now derives that content and stores it, so undoing such a deletion
works locally.

### Fixed — on Windows, re-checking out an unchanged file was reported as a write

`checkout --snapshot-materialize` and `--patch-materialize` decide "unchanged" by comparing the file's
bytes and then its POSIX mode. On a platform with no observable POSIX mode — Windows — there is no mode to
compare, so the comparison never matched: every file whose bytes already matched was counted under
`written files:` instead of `unchanged files:`, and the mode was set again for it. Identical bytes are now
`unchanged` there, as they already were on Linux. **Nothing on disk changes**: setting the mode is a
documented no-op on Windows, so this corrects a count and stops work that achieved nothing. A file that
disappears mid-checkout is still refused, on every platform.

### Fixed — a checkout retry that only fixes a file's mode makes the write durable

When a checkout wrote a file but failed to sync its directory, the next checkout found the file's
bytes already in place and only corrected its mode — without syncing the directory, so the earlier
rename could stay undurable across a crash. The replay materializer now re-syncs the directory on
that path too.

### Fixed — nothing to invert is a precondition, not an encoding error

`prikk inverse-plan`, `rollback-preview` and `rollback-draft` on a ref whose history carries no
operation to reverse now fail with `precondition not met: heads/main has nothing to invert: …`, naming
the ref, instead of `canonical encoding error: patch operations must contain at least one operation`.
The exit code is unchanged (`1`).

### Fixed — merging a branch that edits a file more than once after the branch point

`prikk merge` and `prikk merge-evidence` refused a healthy merge with `pair_replay_failed` whenever either
side changed one file more than once after the baseline: two edits of one file, an edit then a delete,
two permission changes, an edit and a permission change, a new file edited after it was added. The
evidence now judges each side's changes to one file by their net effect from the baseline, and uses that
only when replaying it reproduces the side exactly; a change and its undo are set aside only when the
other side does not touch that file. The merge still adopts the original patches unchanged. Two sides
that change the same part of one file still refuse, as `pair_conflict` or
`same_node_text_transform_deferred`. Some ordinary histories still refuse, as the merge guide lists: a side
that renames a file (`unsupported_operation`), and a side that adds a file and then deletes it or changes
its mode, or deletes a file and adds another at the same path (`sequence_internal_dependency_deferred`).
An operation that does not replay because an earlier change on its side touched the same file now
reports `sequence_internal_dependency_deferred`, not `pair_replay_failed`. `merge-evidence` names a run judged this way by
its first operation and `folded-through=` its last, in the original sequence. A right-side operation that
does not replay is now shown as the right operation, not as the left operation at the same index.

### Changed — a merge that is not proven confluent is a precondition, not an integrity error

`prikk merge` refusing because the two sides are not proven confluent from the baseline now fails with
`precondition not met: merge refused: …` instead of `integrity error: merge refused: …`. The words after
the prefix and the exit code (`1`) are unchanged. A merge whose inputs are damaged, such as a missing
block, is still an integrity error.

### Changed — three more merge refusals name their class, not damage

- `prikk merge` from a branch with nothing new since the baseline fails with `precondition not met: … has
  no patches to adopt since baseline …`, not `integrity error:`.
- `prikk merge` and `prikk merge-evidence` given a `--baseline-block` that is not an ancestor of a side fail
  with `precondition not met: baseline Block … is not an ancestor of target Block …`.
- A merge whose target ref another writer advanced while the evidence was gathered fails with `lock
  conflict: ref … advanced during merge evidence gathering; retry`.

The words after the prefix and the exit code (`1`) are unchanged in all three.

## 0.42.0 — 2026-09-13

### Changed — breaking once for Rust callers: two report types are `#[non_exhaustive]`

`prikk_store::ShowPatch` (which gained `queued`) and `prikk_store::QueuedPatchEntry` (which gained
`message`) are now `#[non_exhaustive]`, like the report types before them: code outside the crate reads
their fields but can no longer build them with a struct literal. `prikk-store` also gains
`current_branch`, `switch_branch` and `BranchSwitchReport` (itself `#[non_exhaustive]`). The command
line is unaffected.

### Added — a queued patch's message, and `show` on a queued patch

`status --format json` now carries each queued patch's `"message"` (after `"patch_id"`; `null` when
the patch has none), decoded exactly as `log` prints it. `prikk show <patch-id>` accepts the id of a
committed but unsealed patch: it renders as that patch will once sealed, with `"queued": true` in
`show-report-v1` and a `queued: yes` line in prose. Both asked for by
[stikk](https://github.com/prikk-vcs/stikk) in its letter 011, so a front-end can show the queue's
content, not only its paths.

### Changed — `show` on an id found nowhere is a precondition, not an integrity error

`prikk show <id>` for an id in neither the object store nor the active WAL now fails with
`precondition not met: no object <id> in the object store or the active WAL; …`, naming where each
kind of id is listed, instead of `integrity error: no object <id>`. The exit code is unchanged (`1`).

### Fixed — an unrepresentable file name now reports the refusal `commit` gives it

A worktree file whose name no repository path can hold (a backslash, or a non-UTF-8 name) was listed
by `worktree-status` as an `unsupported-path` entry with `"authoring": "authored"` and no refusal,
while `prikk commit` refused the very same name. The entry now carries `"authoring": "refused"` and
the exact text `commit` prints, and counts in `refused_count` and `refused paths:`; its `kind` and
`detail` are unchanged. Reported by [stikk](https://github.com/prikk-vcs/stikk) in its letter 010.

### Changed — that entry's `path` is relative to the worktree root

For `unsupported-path` entries only, `path` is now the file's OS name relative to the worktree root,
rendered lossily, instead of the absolute filesystem path. No consumer displayed these entries
(stikk never rendered them); every other kind's `path` was and stays repo-relative.

### Added — `prikk branch switch`

```text
prikk branch switch heads/<name>
```

Moves the worktree to another branch's files and then points `.prikk/current-branch` at it. It
refuses, writing nothing, when the branch does not exist or is closed, when the active WAL holds
unsealed work for a different branch, when the worktree has changes against the branch being left,
or when an untracked file sits where the other branch has a file. Untracked files are never touched,
and a file of the old branch is deleted only when its bytes are still exactly the old branch's.

An interrupted switch leaves no torn file and the pointer on the old branch; `commit` refuses until
the worktree is re-verified, and running the same `branch switch` again completes it.

`status` now prints `current branch:` and carries `"current_branch"` in `status-report-v1`. The
`branch --help` note is replaced by the synopsis.

### Added — the current branch: `--ref` defaults to it

`.prikk/current-branch` holds one local branch ref name. `init` and `setup` write `heads/main`, and
every command whose `--ref` used to default to `heads/main` now defaults to that file instead:
`commit`, `seal`, `log`, `checkout` (every mode), `worktree-status`, `inverse-plan`,
`rollback-preview`, `rollback-draft`, `rollback-draft-verify`, `bundle preview`, and `branch create
--from`. `--ref` given explicitly behaves exactly as before.

**Nothing changes for an existing repository.** A repository created before this release has no
file and reads as `heads/main`; no command writes the file for you.

The pointer is a default, never an authority: `verify`, trust, signing, `bundle` and `sync` do not
read it, and it is carried by no object or artifact. A file that is malformed, or names a branch
that does not exist or is closed, makes those defaults refuse with a precondition naming the file;
`prikk doctor` reports the same as a warning.

`worktree-status` and `log` print `current branch:` and carry `"current_branch"` in their JSON
documents; `branch list` marks the current branch with `*` and carries `"current"` on each entry.
All three JSON additions are additive within their existing schema versions.

## 0.41.0 — 2026-09-12

### Added — `prikk key status`: can I sign here, and with which key?

```text
prikk key status [path] [--role author|maintainer] [--format json]
```

Reports, per role, which seed input is in effect, the path it resolves to, whether that file is
usable and if not why (missing, an override naming a file that is not there, readable by group or
others, undecodable), the key id, and how that key id relates to what this repository has already
recorded — `unrecorded`, `matches`, `mismatch`, or `not-adopted` for a maintainer key. Public
material only; it never prints a seed and never signs anything.

**Every not-ready state exits `0`.** "No, because the seed is missing" is an answer to "can I sign?",
and a non-zero exit would make it indistinguishable from a repository that cannot be read.

`--format json` emits a `key-status-v1` document. This is for [stikk](https://github.com/prikk-vcs/stikk),
which needs to know whether to offer a commit button before the user presses it rather than after,
and which asked for exactly this in its letter 007.

`commit`, `seal` and `key status` now answer from one computation rather than three copies of the
rules, so a `usable: true` is a prediction of what the signing path will do, not a second opinion.
`prikk key public` reports a missing default seed through the same query and so now names the same
three routes to a key that `commit` does.

### Changed — a stale `PRIKK_AUTHOR_SEED` is now ignored rather than refused

0.40.0 stopped reading `PRIKK_AUTHOR_SEED` / `PRIKK_MAINTAINER_SEED` and **refused** while either was
set, so that no automation could quietly start signing with a different key than it thought it was
using. That window was deliberately one release wide, and it has closed: either variable may now sit
in a shell profile indefinitely, unread, like any other name prikk knows nothing about. Keeping the
refusal past its purpose would only make a harmless leftover look like a fault.

What replaced it is `prikk key status`, above: instead of learning which key is in effect from a
command that refuses, you ask.

### Changed — `--help` now describes what the commands actually accept

Five corrections to the help text, all of them cases where following `prikk --help` literally produced
a refusal or a wrong expectation:

- `setup` was described as *"Init, generate both keys, trust the maintainer key, and print the
  exports"*. Since 0.40.0 the default path prints nothing to export and, on a second project,
  generates nothing — it reuses the keys already in your key directory. It now says so.
- `commit --from-worktree` was shown as required. It is optional, and has been since worktree
  authoring became the only commit behaviour.
- `branch create`, `branch close` and `tag create` were shown taking a bare `<name>`. They require the
  qualified form — `heads/<name>`, `heads/<name>`, `tags/<name>` — and refuse anything else.

The command inventory in the documentation also regained `bundle preview` (shipped in 0.37.0) and
`prikk --version`, both of which it had never listed.

## 0.40.0 — 2026-09-12

### Changed — `checkout --snapshot-plan` on a block with no snapshot is a precondition, not damage

No block-creating path writes a snapshot yet, so *every* block is in this state — and reporting it as
`integrity error:` told users their repository was broken when nothing was wrong. It now reports as
`precondition not met:` and names the route that works:

```
error: precondition not met: checkout target for heads/main does not contain a snapshot blob; no block-creating path writes one yet, so use `prikk checkout --patch-plan --ref heads/main`, which replays without a snapshot
```

The adjacent case — a block that *references* a snapshot Blob which is not there — stays
`integrity error:`, deliberately: that one is damage.

### Changed — breaking once: your keys live in a directory, and a seed is never an environment variable

`prikk setup` now writes `author.seed` and `maintainer.seed` into a key directory and prints

```
your keys are in /home/you/.config/prikk
every new shell finds them -- nothing to export
```

There is nothing to export, nothing to paste, and nothing to redo after a reboot. The directory is
`$XDG_CONFIG_HOME/prikk` (else `$HOME/.config/prikk`) on Linux, macOS and BSD, and `%APPDATA%\prikk`
on Windows — one candidate per platform, resolved by prikk itself with no new dependency.

Each role's seed is read from exactly two places, in order, and no third:

1. `PRIKK_AUTHOR_SEED_FILE` / `PRIKK_MAINTAINER_SEED_FILE`, if set — a path;
2. otherwise the key directory's `author.seed` / `maintainer.seed`.

An override that is set but missing is a refusal, never a silent fall back to the default — a typo in
the path must not sign with a different key than you named. `PRIKK_AUTHOR_KEY_ID` and
`PRIKK_MAINTAINER_KEY_ID` are unchanged and now default to `author` / `maintainer`.

**`PRIKK_AUTHOR_SEED` and `PRIKK_MAINTAINER_SEED` are no longer read, and setting either is a
refusal:**

```
error: precondition not met: PRIKK_AUTHOR_SEED is no longer read; your keys are in /home/you/.config/prikk (or set PRIKK_AUTHOR_SEED_FILE)
```

**Refusing, not ignoring, is the point.** An environment variable is readable by every child process,
lands in process listings, and survives in shell profiles long after the key it holds has changed —
so a silent ignore would let automation keep running while signing with a key nobody meant. The
detection is removed in **0.41.0**, one release from now; after that a stale variable is simply
unused.

On Unix the key directory is created `0700` and each seed `0600`, and **prikk refuses to read a seed
file that group or others can read**, naming the mode and the `chmod` that fixes it. On Windows there
are no mode bits: the directory relies on `%APPDATA%` being per-user by platform ACL, which is now
stated in the documentation rather than assumed. `prikk key generate --out <arbitrary path>` still
refuses on Windows for the same reason it always has.

`prikk key public --seed-env <NAME>` is replaced by `prikk key public [--seed-file <path>]
[--role author|maintainer]` — with no arguments it reads your key directory's `author.seed`. There is
no longer an environment variable for it to name.

`prikk setup` in a **second** project reuses the keys already in your key directory rather than
minting new ones — it initializes the repository, adopts the maintainer key you already have, and
prints `using your keys in <dir>`. Nothing is written, and a key directory holding one seed but not
the other is refused before anything is created rather than half-completed.

**Migrating:** run `prikk setup` in a new project directory, or write your existing seed to
`<key dir>/author.seed` at mode `0600` (`prikk key generate --out <that path>` creates the directory
for you), then remove the old `export PRIKK_*_SEED` lines from your shell profile.

### Fixed — concurrent object writes no longer corrupt the object index

Two commands that both wrote objects at the same moment could leave the repository failing `prikk
verify`, with no user-reachable repair. Reproduced with twelve concurrent `prikk tag create` in one
repository:

```
error: integrity error: index entry for 51ad40b6… resolves to an envelope with computed id 95b7a194…
```

The object containers are opened `O_APPEND`, so the records themselves were never at risk — both
landed intact. What raced was the *index*: an entry's offset is read from the container's length
before the append and written to the index after it, so two writers reading the same length recorded
the same offset and one entry then pointed at the other's record.

Every object append — `commit`, `seal`, `merge`, `tag create`, `branch create`, `bundle import`,
`sync accept/build/seal`, and ref publication — now takes a new object-store lock across the whole
append. It is held at the single function all of them funnel through, which is what closes the five
paths (`merge`, `tag create`, `sync build`, `bundle import`'s object loop, `sync accept`'s first
phase) that previously held no lock whatsoever.

### Added — `prikk doctor --repair-index`

Rebuilds the object index from the containers, for a repository that already hit the defect above.
`rebuild_index_from_containers` has existed and been tested since format 3, but nothing a user could
type reached it; `prikk verify` would fail, `prikk tag` would error, and there was no way forward.

```
$ prikk doctor --repair-index
object index: rebuilt from containers (7 -> 7 entries)
  entries relocated: 1
  objects recovered: 1
```

The repair takes the object-store lock for its whole run, scan and install together, so it refuses
with `lock conflict` rather than racing a concurrent writer — and cannot install a rebuilt index that
predates someone else's append.

The containers are the source of truth and are never written — the repair touches the index alone,
which is asserted by comparing container bytes across a repair, not merely intended. The new index is
installed atomically (write, fsync, rename), so an interruption leaves one whole index and the retry
still works. On a healthy repository it reports `object index: nothing to repair` and writes nothing,
so running it twice changes nothing. `prikk doctor` without the flag still only diagnoses.

### Changed — two commands that both write objects now refuse instead of interleaving

The object-store lock is fail-fast, like every other lock in prikk. Two commands appending objects at
the same moment no longer both proceed: one reports

```
error: lock conflict: container:object-store lock already exists: …/containers/objects.lock
```

and does nothing. Previously both usually succeeded — and sometimes left the index wrong instead. A
refusal you can see and retry replaces a corruption you cannot.

One consequence worth knowing: if the lock file's own creation fails partway (a sync error, a full
disk), the file can remain while the acquisition reports failure, and later object writes meet `lock
conflict` until `prikk unlock` clears it. That is prikk's existing, deliberate posture for every lock
— it never decides on its own that a lock is stale — but this is the first time it applies to the
object-write path.

### Fixed — `prikk setup` refuses an existing repository instead of half-running on it

Pointed at a directory that already held a repository, `setup` printed `initialized Prikk repository
at …`, minted two fresh keys, wrote any `--author-seed-out`/`--maintainer-seed-out` file, and only
then failed on the already-adopted maintainer key id. The existing repository was never damaged, but
the command claimed to have initialized something it had not, and **left two seed files on disk
belonging to keys no repository adopted** — which a user has every reason to mistake for their own.

It now checks for `.prikk` before anything else and refuses:

```
error: precondition not met: ./r already holds a repository; to use your existing keys here run `prikk trust maintainer add` (see `prikk key public`), or pick a different directory for a new project
```

Nothing runs: no `init`, no key generation, no seed file, no output line. Creating a fresh
repository — including at a path whose parent directories do not exist yet — is unchanged.

### Fixed — `prikk --help` now says that `log`, `branch` and `tag` take `--format json`

The three listing commands gained `--format json` in 0.39.0 and their synopsis lines did not mention
it, while nine other commands' did. The flag worked; it was undiscoverable from `--help`.

The check that keeps this from recurring is derived rather than listed: a test reads `prikk --help`,
extracts every invocation it advertises, and asks each one's parser — by whether it distinguishes
`--format` from a flag nothing could know — whether it accepts the flag. It then asserts the two
agree **in both directions**, so a synopsis cannot advertise a flag the parser refuses either. No
command is named in the test, so the next one to gain the flag is covered without anyone remembering
to add it.

`docs/src/reference/commands.md` and the history guide's synopsis carry the flag too.

## 0.39.0 — 2026-09-12

### Added — `--format json` for `prikk log`, `prikk branch` and `prikk tag`

The three listing commands were the only read surfaces without machine-readable output; nine
others already had it. Schemas `log-report-v1`, `branch-list-v1` and `tag-list-v1`, hand-built like
every other emitter — no serialization dependency was added and the crate count is unchanged.

`log` mirrors the prose per block: id, ref-state id, update sequence, kind, rollback flag, parent /
patch / rollback-patch / required-attestation counts, and the patch messages that exist (only
patches carrying a message get an entry, alongside the separate count — the asymmetry the history
struct already has, not padded out). A genesis block's previous ref-state is `null`, not omitted and
not an error. `branch` reports open branches (closed ones only with `--all`, as prose does), each
with a `closed` boolean rather than the prose marker, and lists received refs in their own array
because their closed state is never decoded by the listing path. `tag` reports each tag's ref name
and target block id. An empty listing is `[]` at exit `0`. Exit codes are RFC 121's: `2` for a
malformed `--format`, unchanged everywhere else.

`prikk tag --format json` — the bare form, without `list` — did not previously reach the listing at
all: unlike `branch`, `tag` had no leading-flag dispatch arm, so a flag-first argument list was an
unknown subcommand. That arm now exists, matching `branch`. No prose line changed.

### Fixed — `prikk branch` no longer lists tag refs

`prikk branch` had always listed tag refs alongside branches: the listing never filtered by ref
kind, while `prikk tag` always did. In prose that was a display slip; in `branch-list-v1` it would
have been structured data asserting a tag is a branch, carrying a `closed` field that means nothing
for one. The listing now filters to branch refs in both forms, so the schema never shipped the
wrong row. `prikk tag` is unchanged and still lists every tag.

A received *tag* — imported by `bundle import` from an origin's own tag ref — is still reported in
`branch-list-v1`'s `received` array, which carries no kind. It is the only listing that reports it
at all today (`prikk tag` lists local tags only), so this is left as-is pending a decision rather
than removed.

### Changed — three trust refusals now say what they are: a precondition, not damage

Three refusals on the trust path reported the wrong class, and one of them is the first thing every
second project hits. **Sealing in a repository that has adopted no maintainer key yet** said
`integrity error: publication trust policy is missing or unreadable` — nothing was missing and
nothing was damaged; no key had been adopted. It now reads:

```
error: precondition not met: no maintainer key is adopted in this repository yet; run `prikk trust maintainer add` (a trust policy container that replays empty reads the same way -- run `prikk doctor` if a key was adopted here before)
```

The parenthetical is deliberate: a trust policy container damaged badly enough to replay as empty is
indistinguishable, at that read, from one never written, so the message names the common cause and
the step without claiming the narrow case impossible. A genuinely damaged container still has its
own separate message.

The other two: **adopting a key id already adopted with different material** (a trust-on-first-use
collision, which is why `prikk setup` in an existing repository always refuses) and **sealing under
a key id the repository has not adopted** both reported `invalid signature` — no signature was
checked in either case. Both are now `precondition not met`, and both now say what to do.

**Exit codes are unchanged** (RFC 121's `1` for all three), and the neighbouring refusal that *is* a
key-binding failure — a trusted key id whose material does not match — still reports `invalid
signature`.

### Added — `prikk worktree-status` says which paths `prikk commit` would refuse

`worktree-status` answers "what would the next commit author?". It could not answer the other half:
a path the commit would *refuse* was listed as an ordinary change, and the only way to find out was
to run the commit and read the error. Every change entry now carries an authoring verdict, and a
refused entry carries the reason.

In prose, a `refused paths: N` counter sits beside `unsupported paths: N`, and a refused entry line
gains a bracketed suffix: `modified a.txt — tracked path is not a regular file [refused: ...]`. The
suffix is bracketed and trailing on purpose — the first word of an entry line is still the change
kind, so a reader that splits on it is unaffected. In `--format json`, a top-level `refused_count`
and, per change, `"authoring": "authored" | "refused"` with `"refusal": null` or the reason string.
Both fields are additive within `worktree-status-report-v1` (the `declarations` precedent); a
consumer written against the older field set reads the new documents unchanged, and there is a test
that does exactly that.

The verdict is not a second opinion. `commit`'s own refusal paths and `worktree-status` call one
shared classifier and render its decision through one conversion, so the reason string the status
report prints is the string `commit` prints — a single test drives both commands against one
worktree and compares them to each other rather than to two hand-written expectations.

`refused` is orthogonal to `kind`: an entry can be `modified` and refused, or `untracked` and
refused. In particular it is not `unsupported-path`, which keeps its existing meaning of a name the
repository cannot represent.

A **dangling** symlink at a tracked path — one whose target does not exist — is refused here too.
Presence is checked without following the link, so such a path reports as `modified` and refused
rather than as `missing`, which is what `commit` has always seen. A path that is genuinely absent is
still `missing`, with no refusal.

**Known limit.** A worktree that contradicts a live `prikk mv` declaration is refused by `commit`
but is not a property of any single path's entry, so it is not reported as a refused path; the
existing `live rename declarations` lines are where that case is visible. `refused paths: 0` means
no path's own entry is unauthorable, not that the next commit will certainly succeed.

**Library note.** `WorktreeChange` gains a public `refusal: Option<String>` field and
`WorktreeStatusReport` a `refused_count()` method. The method is additive; the field is not — a
downstream struct-literal construction of `WorktreeChange` needs updating. The Rust type carries one
`Option`, not the JSON's two fields, so an "authored" entry with a reason attached cannot be
represented at all; `authoring` is derived at the emitter.

`WorktreeChange`, `WorktreeStatusReport`, `QueuedOperationEntry`, `MergeEvidenceDisplayOperation` and
`WorktreePatchCommitReport` are now `#[non_exhaustive]`. **This is breaking once, deliberately:** a
downstream struct literal of any of the five stops compiling (`error[E0639]`), and every later field
added to them is then free. All five are report types the library *produces* — none is an input to
any public function — so nothing outside this crate has a reason to construct one. Reading every
field, matching on one, and cloning are all unaffected. Four of the five gained a field in 0.38.0,
which was the same breakage without the attribute to end it.

### Changed — two authoring refusals now say what they are: a precondition, not damage

A worktree symlink where a file is expected, and a text↔binary kind change on a tracked node, were
both reported as `integrity error:` — the class that means the repository is damaged. Neither
damages anything: no lock is held, no retry helps, and the caller fixes both by changing the
worktree. They now report as `precondition not met:`, alongside the rename-declaration refusal that
already did. Exit codes are unchanged (`1`), and this is the same RFC 132 per-site reclassification
practice as the trust sites above — no error variant was added or removed.

The reclassification is what made the new `worktree-status` field possible to state honestly: a
command that tells you in advance that the commit will refuse cannot then call that refusal damage.

### Fixed — `prikk branch create --from` accepts a tag ref

`--from tags/v1` reported `error: object type mismatch: expected block, got tag`: the tag object was
being read *as* a Block. `--from <ref>` means "at the Block this ref names", which is what every read
surface already did, so a tag ref now dereferences through its tag object and the new branch is
published at the Block the tag names. The existing check that the target Block exists is unchanged —
it now runs against the resolved Block rather than against whatever the RefState pointed at.

### Changed — `prikk tag create --target` refuses a tag ref, and says what to pass instead

`--target tags/v1` used to report `error: object type mismatch: expected block, got tag`, the class
that means the repository is damaged. Nothing is damaged: a tag ref is simply not something
`--target` accepts. It now reports

```
error: precondition not met: --target names a tag (tags/v1); pass the block id it points at, or a branch ref
```

**Deliberately a refusal rather than a dereference.** A tag is one hop from its Block — ref → tag
object → block — and a tag of a tag is outside that model. Resolving silently would make
`--target tags/v1` and `--target <that tag's block>` produce identical history, so a reader could no
longer tell which had been asked for. `--target <block id>` and `--target heads/<branch>` are
unchanged, and both are named in the message.

### Changed — one ref-tip resolver instead of two identical copies

`patch_replay` and `patch_inverse` each carried a private `current_target_block` with the same
signature and a byte-identical body. That duplication is why the tag-ref fix reached `checkout` and
not `inverse-plan`: one copy was changed and the other was not, and a comment in the changed one
asserted, wrongly, that they were shared. There is now one `refs::read_current_ref_tip_block`, in
the module that already owns ref reading and the two-hop resolver it wraps; both callers lost their
direct `RefStore`, `RefStatePayload` and `RepositoryLayout` imports as a result. No behaviour change.

**Library note.** `resolve_ref_tip_block` is now `pub` (one new export), so `prikk branch create`
can dereference a tag through the shared resolver instead of becoming a seventh hand-written copy of
the same two hops.

### Fixed — `prikk inverse-plan`, `rollback-preview` and `rollback-draft-verify` accept a tag ref

All three answered `error: object type mismatch: expected block, got tag` for a perfectly valid tag
ref. They reach a resolution site of their own — a second function with the same name and nearly the
same body as the one the `log`/`checkout` fix below routed through the shared resolver — so fixing
that one did not fix these. Both now call `refs::resolve_ref_tip_block`; neither calls the other.

`prikk rollback-draft --append-inverse` still requires a branch ref, unchanged: it appends to that
ref's active WAL, and a tag names no WAL.

### Fixed — `prikk log` and `prikk checkout` accept a tag ref

Both refused one. `prikk log --ref tags/v1` reported `integrity error: history object … is tag,
expected Block` and `prikk checkout --ref tags/v1` reported `object type mismatch: expected block,
got tag` — a tag ref-state names a tag object, which names the Block one hop further on, and neither
command took that hop. `prikk bundle export --ref tags/v1` always did, through a shared resolver;
these now use the same one rather than a fourth copy of the walk.

A tag below the branch tip now reports the **tagged** Block: `log` shows its history, `checkout
--plan-only` names it as `target block:`, and `checkout --patch-plan --content-path <path>` returns
the content at that Block rather than at the tip. `prikk inverse-plan` resolves a tag ref for the
same reason, sharing the same lookup.

Branch refs are unaffected, byte for byte. `prikk worktree-status --ref tags/v1` still refuses — a
worktree baseline is a branch, and that refusal is correct.

## 0.38.0 — 2026-09-10

### Added — `prikk mv <old> <new>`: declared move and rename authoring

The first prikk command that authors a `RenamePath`. Renames are never inferred from content — the
machine never compares bytes to guess that an untracked file is really a missing one, moved; a
rename only ever comes from this explicit declaration. `prikk mv` keys its behavior on existence
only: if `<old>` exists and `<new>` does not, it performs the move and records the declaration; if
`<old>` is already gone and `<new>` exists (the ordinary flow of running a shell `mv` and only
afterward remembering to tell prikk), it records the declaration alone, touching no bytes; if both
or neither exist, it refuses. The declaration is durable and authored into the next `prikk commit`,
not immediately — `prikk worktree-status` shows every live declaration, in prose and in
`--format json` (also new). Renaming a node more than once before a commit collapses to its net
move (`mv a b` then `mv b c` authors one `RenamePath`, `a -> c`, never two hops); a declaration that
returns to its starting point is dropped, authoring nothing. A worktree that contradicts a live
declaration at commit time refuses the whole commit, naming the declaration, rather than silently
dropping it. This is the first sealed prikk history to ever contain a rename.

Every declaration that resolves to something other than the rename it asserted is now named, with
what it became: `prikk commit` prints one line per such declaration alongside the operations it
authors (a destination deleted or excluded by `.prikkignore` nets to a plain deletion; a source that
was never a tracked node has nothing to rename), and `prikk mv` itself discloses a round trip that
nets to no move, since that one is resolved immediately, not at the next commit. Every outcome was
already correct; only the silence about it was fixed.

`prikk commit` may now also print a hint for a plain shell move it was never told about: when a
commit's own delete and create exactly match one deleted path's content to one created path's
content, and the pairing is unambiguous, it prints `hint: looks like <old> moved to <new>; \`prikk
mv\` would have preserved its identity` — visually and grammatically distinct from a disclosure
line (unindented, conditional tense, no `declaration` prefix), printed after every operation and
disclosure, never interleaved with them. The hint authors nothing and never changes what a commit
authors; it may also be wrong, which costs a line of output, not a fact in history. A declared move
never reaches it (it already authored a `RenamePath`); an ambiguous set (more than one deleted or
created path sharing the same content) prints no hint rather than guess a pairing; more than five
unambiguous candidates in one commit print a single summary line instead of one per pair.

### Added — `rename-destination-conflict`: a thirteenth conflict witness, reachable through `prikk merge-evidence`

`prikk merge-evidence` can now classify the case only declared renames make reachable: two sides
each renaming the *same* node to two *disjoint* destinations. Distinct from the existing
`same-path-create` witness by design — one node with two competing paths, versus two nodes
competing for one path — and its resolution is the mirror image: *choose which destination wins*,
not *choose which node wins*. A rename onto a path a different node's own operation also claims
still classifies as `same-path-create`, unchanged. Classification only; prikk still refuses to
author a conflict resolution automatically.

Reaching `prikk merge-evidence` itself needed a second fix: whole-sequence confluence checking used
to give up on any operation sequence containing a rename (or a symlink operation) before pairwise
classification ever ran, regardless of whether that pairwise check could actually resolve it. That
now happens the other way around — pairwise classification runs first, and the sequence-level check
only falls back to its own answer when no pair resolves anything, which by construction can only
happen when one side has no operations to pair against at all. Every other conflict-witness kind
classifies exactly as it did before this change.

### Changed — a rendered rename always names who asserted it

`show`, `status --format json`, and `prikk merge-evidence` now report the AUTHOR signature key id
alongside every `RenamePath` they render — the signer is recoverable in the same answer as the
rename itself, never a separate lookup. This is structural: each surface's own read type has no
construction for a rename that omits its asserting key id, so a patch whose AUTHOR signature is
missing fails the command rather than rendering a rename with a blank signer. `bundle preview`
(still delete-plus-create, never a `Renamed` effect — RFC 144 §4m) and `checkout --patch-plan
--format json` (still refuses a `RenamePath` outright) are unaffected; neither presents a rename.

### Added — library API: twelve new exports, nothing removed

`prikk-store`'s root export surface goes from **252 names to 264 — twelve added, zero removed**,
measured by diffing the exported *names* at `0.37.0` against this release rather than the `pub use`
paths, which moved without changing what they export.

**CORRECTED before publication: this is not source-compatible for every consumer, and the first
draft of this note said it was.** A *name* diff cannot see a struct's shape. **Four pre-existing
public structs each gained a public field** — `QueuedOperationEntry` (`content`),
`MergeEvidenceDisplayOperation` (`content`), `WorktreePatchCommitReport` (`declaration_disclosures`,
`move_hints`) and `WorktreeStatusReport` (`declarations`) — and **none of the four is
`#[non_exhaustive]`**. So:

- **Reading fields, calling methods, matching with `..`: unaffected.**
- **Constructing one of those four with a struct literal, or destructuring one exhaustively without
  `..`: breaks**, and needs the new field added.

Crate source APIs are an explicitly unstable compatibility surface, so this is permitted; it is
stated because the alternative was a claim that was simply false.

- **Rename declarations** — `RenameDeclaration`, `read_rename_declarations`,
  `record_rename_declaration`, `clear_rename_declarations`, `DeclarationRecordOutcome`. The durable
  declaration `prikk mv` writes and `prikk commit` consumes.
- **Commit-time disclosure and move hints** — `DeclarationDisclosure`,
  `DeclarationDisclosureReason`, `MoveHints`, `MoveHintCandidate`, `MOVE_HINT_SUMMARY_THRESHOLD`.
  What a commit reports about declarations that resolved to something other than the rename they
  asserted, and about an undeclared move it noticed.
- **The asserting signer, recoverable where a rename is rendered** — `QueuedOperationContent` on
  `enumerate_queued_patches`' entries and `MergeEvidenceDisplayOperationContent` on merge evidence.
  A signed `RenamePath` asserts that *this signer* rewrote one path to another, so every surface
  that presents a rename can recover the AUTHOR key id that asserted it. **The guarantee is
  construction-enforced, not render-enforced**: `kind` remains a stable public string, so a
  renderer can still present a rename without reading `content` — the types make the signer
  impossible to *lose*, not impossible to *ignore*.

Internal module layout moved under RFC 131 (`active` and `worktree_patch` now live under
`commit_boundary`), and that is invisible at the crate root by design.


## 0.37.0 — 2026-09-09

### Added — `prikk bundle preview --input <file>`: what a bundle would do to your repository

Until now, learning what a bundle would do to your repository required `bundle import` first —
admitting its objects into your object store before you could ask. `bundle preview` answers the
same question without writing anything: no objects, no refs, no received pointer, no trust state,
no cache. It reports, at the node level, which paths the bundle would create, delete, edit, or
change the permissions of; whether the bundle's history connects to yours at all (a bundle with no
shared ancestry is a legitimate, reported answer, not an error); whether applying it would conflict
(also a result, not a failure — a conflicting or disconnected bundle still exits `0`); and who
sealed it, with the same "continuity only, not a trust decision" disclaimer `bundle import` already
prints for recorded signer material. `--format json` makes all of this machine-branchable. Until
rename authoring lands, a moved path previews as a delete plus a create, and the output says so
rather than let a reader infer intent the repository does not yet record. A local ref that has
never been published — the state before your first `seal`, and the moment you most need to ask
what a bundle would do — now reports `no-local-history` with the bundle's whole content as
`created`, rather than the integrity error it returned before this line landed.

### Added — `prikk checkout --patch-plan --format json`: content at a replayed point

`checkout --patch-plan` already reconstructs every file's bytes to prove a replay, then discarded
them. `--format json --content-path <repo-relative path>` (repeatable) now reports that content for
exactly the paths named — never the whole tree by default, and a bare `--format json` with no
`--content-path` reports metadata only. A requested path the replay never resolved degrades to
`not_found`, not an error; an unsupported operation anywhere in the walked chain still fails the
whole call. Binary content is never emitted as bytes — a binary file reports its blob id and
declared size only. The report's `coverage` field names which operation kinds this replay actually
applied and that the walk is single-parent; it is not a completeness promise. This adds no
comparison surface: prikk still has no `diff`, and comparing two arbitrary points remains a
separate, not-yet-open question — the requesting side takes on that comparison itself.

### Added — measured scale limits, on the Current State page

The documentation's Current State page previously listed only missing *features* under "not a good
fit yet"; it now also says what happens as a repository grows. Sealing cost rises quadratically with
history depth, checkout and merge-evidence both cost roughly `depth^1.45`, and incremental commit
memory is flat to a few thousand tracked files before growing at roughly 1.7 KiB per file — so cost
tracks history depth rather than repository size: a wide, shallow repository is cheap to work with
and a deep one is not. Each figure is published with the evidence behind it, including which of them
rests on the thinnest run, and the deep-history projection is labelled a projection rather than a
measurement.

### Changed — the project's documentation and homepage move to `prikk.org`

`prikk.org` is now the project's permanent home: the landing page, the guide, and the crate's own
`homepage` field. The old `prikk-vcs.github.io/prikk/` address still redirects, so existing links
and bookmarks keep working.

## 0.36.0 — 2026-09-08

### Added — `prikk show`: what a block or patch changed

`prikk show <block-id|patch-id> [--format json]` renders what a sealed block or patch changed:
each operation, the path(s) it affects, and the content it changed. A text edit shows its exact
before and after span, never a synthesized line-oriented diff — prikk's edits are content-anchored
spans, not line ranges. There is no `prikk diff`: comparing two arbitrary points in history is a
separate, materially more expensive question this command does not answer. If a referenced blob is
simply absent from the object store — the ordinary case being a deleted file whose most recent edit
left its old identity unbacked by design, not repository damage — that one piece of content reports
as a named "unavailable" state rather than failing the command; every other operation still renders
and the command still exits `0`. A referenced blob the object store reports as damaged (a
content-hash mismatch, a stored type disagreement, a malformed payload, or a `SNAPSHOT`-kind blob
named where file content belongs) is different: `show` propagates it and the command fails.

## 0.35.0 — 2026-09-06

### Added — `prikk status --format json`, and which patches a seal will freeze

`prikk status` could say how many patches were queued, but not which ones. `--format json`
(`status-report-v1`) now carries everything the prose form does, plus the queue itself: for each
queued patch, in queue order, its patch id, its operations' kinds, and the paths those operations
affect. This is for knowing *which* patches a seal will freeze, not only how many — the same
information a seal ceremony needs to ask for informed consent before an irreversible act, not just
a count of how much is about to happen. Bare `prikk status` is unchanged and pays nothing new; the
queue is only resolved when `--format json` actually asks for it.

### Changed — six more refusals now say `precondition not met`, not `lock conflict`

A full active-patch queue, an active WAL owned by the wrong ref for a commit, an incomplete ref
publication, a non-empty active WAL at rollback-draft or seal-from-accepted time, and an active WAL
holding more than a rollback draft at verify time were all reported as `lock conflict: ...`. None
of them involve a lock: nothing is held, no other writer is racing, and waiting never made any of
them go away — only running `seal`, `doctor`, or retrying with the right ref did. They now read
`precondition not met: ...`, matching what was actually wrong and what actually fixes it.

## 0.34.0 — 2026-09-06

### Added — `prikk trust maintainer list` and `check`: asking what a repository trusts

Until now there was no way to ask which MAINTAINER keys a repository currently trusts — a caller
had to attempt a seal and see whether it failed. `prikk trust maintainer list [--format json]`
enumerates every currently adopted key, in adoption order; `prikk trust maintainer check --key-id
<ID> [--format json]` answers whether one specific id is adopted. Both read a policy already
loaded on every seal; neither adds any new state, and neither changes adoption, revocation, or
what `seal` requires.

**`check` exits `0` whichever way the question resolves.** *"Key X is not trusted"* is a successful
answer, not an operational failure — exiting `1` for a negative answer would file a successful
query as a refusal, the exact conflation a machine-readable exit code exists to avoid. `1` and `2`
keep their usual meanings: an unreadable policy is `1`, a missing or malformed `--key-id` is `2`.

### Changed — `trust maintainer add` and `setup` print a derived count, not a literal

Both used to print `policy: required=1` after adopting a key — a literal, from a policy that has
no such field (`MaintainerTrustPolicy` holds a `Vec` and nothing else; trust is any-of-N by
construction). They now print `adopted maintainer keys: <n>`, where `<n>` is read back from the
policy and changes as more keys are adopted. `prikk trust maintainer list` already states what
trust means; this line's job is only to say how many.

## 0.33.0 — 2026-09-06

### Added — `prikk setup` and `prikk key`: a first repository without inventing anything

**Before this release a new user could not reach a sealed commit at all.** It required two 32-byte
seeds invented by hand and a public key derived from one of them — and **no command derived a public
key**. There was no way to do it with prikk.

```console
$ prikk setup ./my-repo
initialized Prikk repository at ./my-repo/.prikk
trusted maintainer key: maintainer
policy: required=1

export these before committing:
  export PRIKK_AUTHOR_KEY_ID="author"
  export PRIKK_AUTHOR_SEED="..."
  export PRIKK_MAINTAINER_KEY_ID="maintainer"
  export PRIKK_MAINTAINER_SEED="..."
note: at least one seed above is now in your terminal scrollback -- treat it as a secret

next steps:
  prikk commit -m "<message>"
  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
```

**Following that output word for word reaches a sealed, verified commit.** Measured on a clean path,
the number of unfamiliar steps drops from **eleven to five**.

- **`prikk setup [<path>] [--author-seed-out <path>] [--maintainer-seed-out <path>]`** — creates the
  repository, generates both keys, registers the maintainer key, and prints what you need next. It
  **shows the trust decision it makes**: registering a maintainer key is a trust act, and a one-shot
  flow that performed it invisibly would teach you that the step is a formality.
- **`prikk key generate [--out <path>]`** — a fresh seed from the OS CSPRNG, with its public key and
  the exact next commands.
- **`prikk key public --seed-env <NAME>`** — the public key for a seed you already hold.

### How prikk handles secrets, stated because it is a deliberate limit

**prikk never invents a location for key material, never reads one back, and never manages its
lifecycle.** It has no keystore and will not gain one.

- `--out` and `--*-seed-out` write a seed **only to a path you name**, mode `0600`, refusing to
  overwrite an existing file and refusing any path inside `.prikk/`.
- **When you give an output path the seed is never printed** — the printed `export` line reads
  `"$(cat <path>)"`, so the secret reaches neither your scrollback nor your shell history. Without a
  path the seed is printed and prikk says so plainly.
- **A seed is never accepted as a command-line argument**, only through an environment variable you
  name. `/proc/<pid>/cmdline` is world-readable on Linux and shells record arguments in history.
- **`--out` is refused on Windows**, because prikk cannot set restrictive permissions there without
  facilities it does not use. Use `prikk key generate` without a path and place the seed yourself.

Durable configuration for policy settings (`PRIKK_ACTIVE_PATCH_LIMIT` and the rest) is **deliberately
not part of this** — see [RFC 135](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/135-first-run-entrance-and-configuration.md).

### Changed — two error messages changed their classification prefix

Reported by an external front-end (stikk) matching on our error text: two refusals were reported
under the wrong error class, because each was built from whichever `PrikkError` variant happened to
be nearest the call site rather than one that describes the condition. Both refusals were already
correct; only the leading word was wrong, and a caller matching on it could reasonably conclude the
wrong thing about what to do next.

```
$ prikk commit --from-worktree --ref heads/other -m "x"
-error: lock conflict: active WAL is owned by heads/main; requested ref heads/other
+error: precondition not met: active WAL is owned by heads/main; requested ref heads/other

$ prikk commit --from-worktree -m "nothing changed"
-error: invalid name: worktree has no node-addressed changes to commit
+error: precondition not met: worktree has no node-addressed changes to commit
```

Neither was ever a lock (nothing is held, no other process is racing this one) or a name-validation
failure (no name is involved). Both are the caller asking for something the current state cannot
satisfy — waiting does not help, only changing the request does — the case `prikk-error`'s new
`Precondition` variant (added non-breaking, since `PrikkError` is `#[non_exhaustive]`) now names
directly. Anything matching on the old `lock conflict:` or `invalid name:` prefix for either of these
two specific messages needs to match `precondition not met:` instead. No other error site, no exit
code, and no command's control flow changed.

## 0.32.0 — 2026-09-05

**Read this before upgrading one machine and not another.** Nothing about using `prikk` changes —
no command, flag, or exit code differs from `0.31.1`. **But repositories written after this change
cannot be read by earlier releases.**

### Breaking change — repositories written here are not readable by `0.31.1` or earlier

`prikk commit -m <message>`'s message is no longer discarded: it is now signed, identity-bearing
evidence, recorded on every `Patch` at **schema 4**, which earlier releases do not admit. This
applies to **every commit**, not only ones that carry an unusual message — `-m` was already
mandatory, so every patch this release authors carries one.

An older `prikk` reads such a repository, or imports a bundle exported from one, and refuses:

```
error: integrity error: format-2 patch does not accept envelope schema 4 (accepted: [1, 2, 3])
```

A bundle offered directly (bypassing repository-level schema admission) refuses earlier still, at
decode:

```
error: malformed persisted data: invalid PatchPurpose canonical form: canonical encoding error: unknown PatchPayload field tag: 6
```

**It fails closed with an accurate message — nothing is corrupted and no history is lost** — but the
older build cannot proceed. Both the local case and the `bundle export` → `bundle import` case were
demonstrated against a `0.31.1` build, not assumed.

**Upgrade every machine that shares a repository before committing with this release.**

**This direction is the one the compatibility contract does not promise.** Repositories written
before this release keep working exactly as they did — a `0.31.1` build still reads and verifies
them cleanly, confirmed rather than assumed.

### Why the schema changed

`prikk commit -m <message>` validated the message, then dropped it — a repository whose whole claim
is that it is evidence could not answer "what was this change?" The message is now an optional,
identity-bearing field on `Patch` (tag 6), mirroring `TagPayload.message`, and is shown per patch
under each block in `prikk log`. A patch written before this change carries no message and shows no
message line — absence, not a placeholder.

Raised by the external architecture audit of 2026-08-31; designed and ruled on in
[RFC 123](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/123-commit-message-and-authorship-metadata.md).

### Changed

- `prikk commit`'s interim note that the message is "validated but not stored" is removed — it is
  stored now.
- `prikk log` prints one line per patch that carries a message, under its block.

## 0.31.1 — 2026-09-05

**Nothing about running `prikk` changes, and this release cannot strand a machine.** No command,
flag, exit code, message, object format or on-disk layout differs from `0.31.0`, and repositories
written by `0.31.1` are readable by `0.31.0` — the opposite of the previous release, which was
one-way. Not one line of runtime source changed between the two tags; only crate manifests and one
test file did.

### Why it exists — the published crates were miscatalogued

Every crate published up to and including `0.31.0` carried no categories, no keywords, and no
`documentation` URL. crates.io renders a crate's page from its **published** manifest, so the fix had
to travel in a release; there was no other way to deliver it.

All eight published crates now carry:

- **categories** — `development-tools`, `command-line-utilities` (checked against the live crates.io
  category list; there is no version-control category anywhere in it)
- **keywords** — `vcs`, `version-control`, `dvcs`, `patch`, `merge`
- **documentation** — a per-crate `https://docs.rs/<crate>` link
- **homepage** — previously set on one crate of eight

### The project has a front page

`https://prikk-vcs.github.io/prikk/` now serves a landing page, and the documentation moved to
`https://prikk-vcs.github.io/prikk/docs/`. **Existing links to the book need `/docs/` inserting**;
links to the site root still work and now land on the front page.

This shipped when it was published, not with this tag — it is noted here because the URL moved.

### Also in this release

- `CONTRIBUTING.md`, describing how work is actually reviewed in this repository.
- A [Git → prikk mapping page](https://prikk-vcs.github.io/prikk/docs/reference/git-mapping.html), a
  command-correspondence table plus the four places the two models genuinely differ.
- A slimmer `README.md`, with the command surface, current state and repository layout routed into
  the book.
- The documentation-currency gate now reads HTML code context, so the landing page's commands are
  checked against the live command registry like every other declared page.

## 0.31.0 — 2026-09-04

**Read this before upgrading one machine and not another.** Nothing about using `prikk` changes —
no command, flag, exit code, or message differs from `0.30.0`. **But repositories written by this
release cannot be read by older ones.**

### Breaking change — repositories written by 0.31.0 are not readable by 0.30.0 or earlier

Every patch this release authors is recorded at **`Patch` schema 3**, which earlier releases do not
admit. This applies to **every commit**, not only ones that edit text.

An older `prikk` reads such a repository, or imports a bundle exported from one, and refuses:

```
error: integrity error: format-2 patch does not accept envelope schema 3 (accepted: [1, 2])
```

**It fails closed with an accurate message — nothing is corrupted and no history is lost** — but the
older build cannot proceed. Both the local case and the `bundle export` → `bundle import` case were
demonstrated against a `0.30.0` build, not assumed.

**Upgrade every machine that shares a repository before committing with `0.31.0`.**

**This direction is the one the compatibility contract does not promise.** `prikk` guarantees that
any release can read every object any prior release wrote, and that identity and signatures never
require migration — **backward, not forward.** Repositories written before this release keep working
exactly as they did, and the operations inside them still resolve through their original scheme,
permanently.

### Why the schema changed

A text edit records *which* span it replaces. Until now that identity included the span's **position
among identical occurrences**, recomputed against whatever the file looked like at the time — so an
edit to one of two identical passages could renumber the other. Schema 3 replaces that with an
identity derived only from content and surrounding context, and guarantees uniqueness when the edit
is authored rather than guessing at replay.

**The old behaviour was not reachable through ordinary use** — every edit is authored against the
result of the ones before it, which kept the numbering consistent — and it was recorded as a known
limitation in `0.30.0`. This release removes the fragility rather than continuing to rely on that
invariant holding.

Found by this project's own patch-algebra property tests
([RFC 134](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/134-text-span-identity-under-composition.md)).

### Changed

- A sequence of operations that cannot compose is now refused as *"sequence operations do not compose
  against a shared baseline"* rather than reported as malformed evidence — the same refusal, named for
  what it is.

## 0.30.0 — 2026-09-04

**A verification and library-surface release.** Nothing about using `prikk` from the command line
changes except two help lines. The one breaking change is in the library API, and it is the kind that
makes *future* releases less disruptive rather than more.

### Breaking change — `PrikkError` (library only, no CLI effect)

- **`PrikkError` is now `#[non_exhaustive]`.** Code that matches on it must carry a wildcard arm.
  **This is the change worth having**: from here, adding a new error variant is no longer a breaking
  change for anyone matching on the type.
- **`Io(String)` became `Io { kind: Option<std::io::ErrorKind>, context: String }`**, and
  `From<std::io::Error>` now preserves the operating system's error kind instead of discarding it.
  `kind` is `None` at the sites that construct the variant by hand — which is most of them today, and
  is recorded honestly rather than filled with a placeholder.

**No message text and no exit code changed.** `Display` renders exactly as before, and the CLI
converts every error to a string before it reaches you, so this release is invisible from the command
line except for the help text below.

Crate source APIs remain an explicitly unstable compatibility surface
([release compatibility](https://prikk-vcs.github.io/prikk/docs/reference/release-compatibility.html)).

### Changed

- `prikk commit --help` and `prikk worktree-status --help` now mention `.prikkignore`, which shipped
  in `0.29.0` without appearing in either.

### Verification

None of this changes behaviour; it changes what the project can catch.

- **Ten doctests on the kernel entry points** — compiler-verified examples on `ObjectId`,
  `CanonicalWriter`, path validation, the Ed25519 surface, and `RefStore::publish`. The workspace
  previously ran **zero**.
- **Property tests for the patch algebra**, covering classifier conservatism and the difference
  between pairwise and full-order replay.
- **A `prikk-benchmarks` workspace member** carrying criterion, outside `default-members` so it
  reaches no product crate's manifest and no shipped dependency graph.

### Documentation

- **`.prikkignore` now has a guide page** describing its syntax, the two commands that consult it,
  the surfaces it deliberately does not affect, and its limits.
- **The architecture reference's `verify` cost section was corrected.** It described `verify` as
  roughly O(N³) — about 34 seconds at 160 blocks — which stopped being true on 2026-08-18. `verify`
  is linear: **27.04 ms at 160 blocks**, and the property is held by a gate.
- **A latent fragility is recorded**, in the architecture reference's known-costs table. A text
  span's identity includes its position among textually- and contextually-identical occurrences,
  recomputed against the buffer in front of it — so a sequence of edits authored against a *shared*
  baseline, rather than each against its predecessor's result, does not replay. It was found by this
  release's own new property tests. Tracked as RFC 134.

  **Corrected 2026-09-04, same day, before any wider claim rested on it:** this bullet first said
  *"`merge` can reach it"*. **It cannot.** Every `EditText` is authored against the text its
  predecessors produced, so the operations `merge` composes carry indices consistent with the replay
  that reproduces them — verified by building the exact two-commit case and replaying it, not by
  reading. **No user-facing path reaches this**; what remains is an unstated invariant that nothing
  checks, and a refusal reported as malformed evidence rather than as what it is.

## 0.29.0 — 2026-09-03

**Generated files can be kept out of a commit.** Until now `commit` scanned and signed everything in
the worktree — a limitation this project's own README named as a reason not to use it. `.prikkignore`
closes that gap. The rest of this release finishes the corrective program for the 2026-08-31 external
audit, **including a correction to something `0.28.0`'s own notes claimed and only half delivered.**

### Added

- **`.prikkignore` — a worktree ignore mechanism.** A file at the repository root, one rule per line,
  each a literal repo-relative path prefix. `target` matches `target` and everything under it, never
  `target2` or `targetfoo` — whole path components, so a rule cannot over-match a differently-named
  sibling. **There is no globbing, no negation, no comments, and no per-directory files**, and that
  is a stated limit rather than a first step: an ignore syntax that nearly matched gitignore's
  semantics would be worse than one that plainly does not attempt to.

  It binds at **discovery only** — `commit`'s worktree walk and `worktree-status`'s, and nothing
  else. Applying, replaying, verifying, and materializing history ignore it entirely, so two
  repositories with different ignore files can never disagree about the same signed history.

  **A rule can never hide a path that is already tracked**, or one under an already-tracked path, so
  adding a line cannot make `commit` see an existing file as deleted. **A malformed `.prikkignore` is
  refused rather than treated as empty.** No file at all means no rules: every existing repository
  behaves exactly as it did before.

  `.prikkignore` is an ordinary tracked file, not configuration — it is committed, signed, and
  travels through `bundle` and `sync` like anything else.

### Fixed

- **A full-disk stdout *and* stderr together no longer exits `101`.** `0.28.0`'s notes announced this
  fix and delivered half of it: the single-stream case was corrected, while
  `prikk verify >/dev/full 2>/dev/full` still panicked, because the error report itself panicked on
  its own failed write. The exit code now stays inside the ruled `0`/`1`/`2` vocabulary even when the
  message cannot be delivered anywhere.
- **`seal` and `merge` now report a bad flag as the usage error it is.** Both acquired the maintainer
  signing key before parsing their arguments, so `prikk seal --nonsense` with no key configured
  reported "maintainer signing is required" and exited `1`. It now exits `2` with the argument error,
  matching `commit` and `rollback-draft`.

### Changed

- A worktree path that is not valid UTF-8 is now reported as an invalid name rather than as a
  repository integrity failure. An empty path remains an integrity failure.
- Three internal `update_seq` increments now refuse rather than wrap on overflow — unreachable in
  ordinary use, changed for consistency with the ref-log's existing checked arithmetic.
- The workspace now denies `unwrap`, `expect`, and direct indexing in product code at build time
  rather than warning, the patch algebra gained oracle-backed property tests, and the three
  check-only CI workflows declare `contents: read` explicitly.

## 0.28.0 — 2026-09-02

**The command line now behaves the way a script expects.** An independent external architect audited
this project at `0.27.1` and found, among other things, that `prikk verify | head` panicked, that
`worktree-status` failed on every repository this tool can create, that a repeated flag silently took
the last value, and that a required commit message was validated and then discarded. This release is
the corrective program for that audit's first two bands. **Almost everything below is a behaviour
change, and each one is named here because `prikk` is pre-1.0 and this file is where such changes are
declared.**

### Breaking change — exit codes

`prikk` previously exited `0` or `1` and nothing else, so a flag typo, a dirty worktree, and a
corrupt repository were indistinguishable to a caller. The contract is now:

- **`0`** — the operation succeeded and did what was asked.
- **`1`** — operational failure: verification findings, integrity failure, a refusal, a dirty
  worktree.
- **`2`** — usage error: unknown argument, missing required flag, malformed value, duplicate flag,
  detected before any repository work begins.

A separate code for "findings" was considered and refused: `verify --format json` already carries
that verdict, structured and three-valued, and duplicating a lossy subset of it into an integer would
give two sources of truth for one question.

**Scripts that branch on the old two-code behaviour need review.** Specific movements:

- `prikk unlock` **declining to clear a lock now exits `1`, not `0`.** It previously reported success
  while the lock was still held — and because its confirmation prompt reads "no" from an empty
  stdin, a non-interactive `prikk unlock … && proceed` was told everything was fine when nothing had
  happened.
- **An unrecognized argument is now refused with `2` instead of being ignored.** `prikk status
  --nonsense` previously printed a normal report and exited `0`; `prikk init a b` silently discarded
  `b`.
- **A repeated flag is now refused with `2` instead of silently taking the last value.**
  `prikk bundle export --ref heads/main --ref heads/other` previously exported `heads/other` with no
  indication which ref it had chosen. Nearly every value-carrying flag in the tool had this shape.

### Breaking change — the format boundary refuses more

Two classes of input that the encoder would never produce are now rejected at decode as well as at
encode, so a hostile or corrupt artifact cannot enter through a path authoring would have refused:

- **File modes must be `0o100644` or `0o100755`.** Materialization applies recorded modes through
  `fchmod`, which would otherwise honour setuid, setgid and sticky bits; the only guard was a check
  in a different subsystem at seal time.
- **Repository paths are length-capped** — 255 bytes per component (`NAME_MAX`) and 1024 bytes total
  (macOS `PATH_MAX`, the strictest total the tool can guarantee). Longer paths previously entered
  signed history and then failed to materialize with a raw OS error. Windows' legacy 260-character
  limit is *not* claimed: it depends on where the worktree root sits and cannot be bounded from a
  repository-relative length.

Repeated singular fields in a decoded record are also refused now rather than silently taking the
last one. **Verified against real committed repository fixtures, including one written by `0.27.0`'s
own encoder: no existing history is refused by any of this.**

### Fixed

- **`prikk verify | head` no longer panics.** A closed reader is not a failure — the tool now exits
  `0` silently, on every platform rather than only where `SIGPIPE` exists. A genuine write failure
  (a full disk on a redirected stdout) still reports, and now exits `1` instead of aborting.
- **`prikk worktree-status` works.** It had been comparing against a snapshot baseline that no
  command has produced since the patch-replay migration, so it failed on *every* repository this CLI
  can create. It now shares `commit`'s own baseline derivation — one computation backing both, so
  they cannot drift apart again — and it says when the active queue belongs to a different ref, since
  an "untracked" file there may be committed-but-unsealed work.
- **`0.23.0`'s changelog entry is restored.** The `0.24.0` version bump replaced its heading instead
  of inserting above it, which attributed the entire `prikk sync` release to `0.24.0`. A gate now
  checks that *every* released tag still has exactly one entry, not just the tag being cut.

### Added

- **Per-command help.** `prikk <command> --help` prints that command's own usage, derived from the
  same table the top-level help renders from. It works before a repository is opened, and anywhere in
  the argument list.
- **Seven flags the help never mentioned** are now documented: `verify --format json`,
  `verify --stop-on-first-error`, `unlock --force` (an alias of `--yes`), `doctor --repair-main-ref`
  (recognized, and always refused, with the reason), and `--message` as the long form of `-m` in
  `commit`, `rollback-draft` and `tag create`.
- **`prikk commit` now says that it discards your message.** The message is still required and still
  validated; it is not stored, it does not appear in `prikk log`, and persisting it is a later
  increment. It was silently dropped before.
- **A security policy.** `SECURITY.md` states where to report a vulnerability privately, what this
  project does and does not promise, and — plainly — that release-signer verification of a `prikk`
  binary is not yet available.
- **Backup and restore documentation**, plus a self-describing bundle manifest, offline
  `bundle verify`, and atomic collision-safe writes on the `bundle export` and `sync` output
  surfaces.

### Changed

- **The project moved to `https://github.com/prikk-vcs/prikk`.** Documentation now lives at
  `https://prikk-vcs.github.io/prikk/`, and the installer downloads from the new location. The old
  repository URL redirects; the old documentation URL does not.
- CI gained a scheduled advisory-database audit, a rustdoc lint gate, and a book build on pull
  requests.

## 0.27.1 — 2026-08-31

**A one-command install, and a beginner's path through the docs.** No library or command behaviour
changed in this release — `prikk` itself is byte-for-byte the same tool as `0.27.0`. This cut exists
so the installer has a release to attach to.

### Added

- **A shell installer and uninstaller**, attached to this release as `install.sh` and `uninstall.sh`
  with their own checksums:

  ```sh
  curl -fsSL https://github.com/nabbisen/prikk/releases/latest/download/install.sh | sh
  ```

  It detects the platform, downloads the matching archive, **verifies its SHA-256 and refuses to
  install if verification fails or if no checksum tool is present**, and puts the binary on `PATH`.
  `--version X.Y.Z` pins a release; `--prefix DIR` chooses the location. The download-then-inspect
  form is documented beside the pipe form. `uninstall.sh` removes the binary and the one marked
  `PATH` block it added, and nothing else. Linux (`x86_64`/`aarch64`) and macOS (Apple Silicon);
  Windows is refused with a message pointing at `cargo install` or the `.zip`.

  **What a passing checksum proves is integrity of transport, not authority of origin** —
  `release-signers.toml` is still empty and fail-closed, so no release yet satisfies the DC-35
  signer-authority audit. The installer says so itself when it finishes.

- **A beginner's on-ramp in the documentation** — a [tutorial](https://nabbisen.github.io/prikk/guide/tutorial.html),
  a [troubleshooting page](https://nabbisen.github.io/prikk/guide/troubleshooting.html), and an
  [FAQ](https://nabbisen.github.io/prikk/guide/faq.html), placed before the signing setup a reader
  previously met first. **The tutorial's commands are run by a test on every change**, so a release
  that breaks them fails CI rather than the reader.

- **Build-from-source guidance for platforms without a prebuilt binary** — other Linux architectures
  build with no reduction in capability; the BSDs compile but are read-only, since repository
  mutation is refused off Linux, macOS, and Windows.

### Fixed

Nothing — no behaviour changed.

## 0.27.0 — 2026-08-28

**`prikk unlock` no longer fails on the repository it exists to recover.** On `0.26.0`, a repository
missing `.prikk/refs/locks` — one directory — defeated the command you run precisely when a lock is
wedged. It is fixed, and `doctor` now names damage of that kind instead of leaving it to be inferred
from a command that died. Everything else is smaller.

### Fixed

- **`prikk unlock` tolerates a missing `refs/locks`.** It previously returned
  `i/o error: directory is absent: refs/locks` and cleared nothing.
- **`prikk verify` tolerates a missing `refs/tmp`.** It previously failed its `Refs` stage and, under
  `--stop-on-first-error`, halted every downstream stage — so one missing directory reduced the whole
  report to almost nothing.
- **`prikk doctor --repair-wal-tail`'s refusal no longer blames `verify`.** It said *"repository
  verification has errors"* for checks that are not part of `verify` at all, sending readers to look
  at output that had nothing to say.

### Added

- **`prikk doctor` reports every required directory that is missing or occupied by the wrong kind of
  entry**, sourced from the same inventory `init` creates from. Nothing checked these after a
  repository was created; the old failure was an accident of a directory read, not a check.
- **`prikk verify` states how many active sessions exist and that it covers the default one only, by
  construction** — in prose, and as an `active_sessions` object in `--format json`, so a CI gate can
  act on `count` versus `verified_count` rather than parse text. Existing keys are unchanged.
- **`prikk doctor` reports each active session's write-ahead-log and reference-name metadata state.**
- **`prikk doctor --repair-wal-tail` repairs each active session independently**, naming any it
  skipped and why, and exiting non-zero when it skipped one. Damage in one session no longer prevents
  recovering another.

### Changed — library API

`prikk-store`'s `DoctorIssue` gained an `active_session` field and `DoctorRepairReport` gained an
`active_repairs` field. **Both structs have public fields and no `#[non_exhaustive]`, so code
constructing either with a struct literal must be updated.** Reading them is unaffected.

### Groundwork, not yet usable

Most of this release is the mechanism for concurrent workspaces (RFC 108): the active-session
directory is fully general, every diagnostic surface handles more than one, and recovery is
independent. **No command creates a second workspace, and none of this is reachable yet** — naming,
command surface, and whether a workspace can be shared are all still undecided.

## 0.26.0 — 2026-08-26

**crates.io still serves `prikk`'s description as `"Prikk CLI initial scaffold."`, and
`prikk-store`'s as `"Prikk storage crate scaffold."`** — both fixed in the repository since, but a
published description only updates on the next publish, and the seven crate READMEs that render
beneath it carry the same stale text. This cut exists to correct that. Everything else is smaller.

### Added

- **Conflict witnesses now report a path.** Ten sites previously discarded one that was available
  — merge evidence now says *where* a conflict is, not only that one exists. This is the one
  behaviour change in this release, and it is why the version moves rather than the patch level.
- **An install guide**, which the documentation site never had: checksum verification per
  platform, `PATH` setup, confirming the install, and uninstalling.
- **Corrected crate metadata.** All eight published descriptions and seven library-crate READMEs
  rewritten to reflect current posture instead of scaffold-era placeholder text.

### Fixed

Nothing user-facing beyond the additions above.

**Everything else is documentation currency and test-gate hardening.**

## 0.25.0 — 2026-08-26

**`prikk verify --format json` is this release — the first machine-readable output the tool has
ever had, and the thing that makes a CI publication gate possible without grepping prose.**
Everything else is smaller.

### Added

- **`prikk verify --format json`.** Emits a `verify-report-v1` document: a schema version, a
  verdict (`ok` plus every currently-failing condition, derived from the same nine-condition
  declaration `verify`'s exit code reads — the two cannot disagree), and one entry per
  verification stage. A CI job can finally assert on `verify` without grepping prose, and the
  prose output is unchanged.
- **Conflict witness kinds now reach merge evidence.** Twelve typed kinds that previously never
  left `patch_algebra`'s internals — why two operations conflict, not only that they do — now
  appear on `MergeEvidenceDisplayItem` (see Breaking change, below).
- **An MSRV rise policy, documented and gated.** MSRV rises only when a dependency or language
  requirement forces it, never for convenience, and a rise is a minor-version event whose
  `CHANGELOG.md` entry names the requirement that forced it. Six live transcriptions (the
  toolchain pin, the CI job name, and prose/gate-command lines in two reference pages and
  `rfcs/EXECUTION-ORDER.md`) are now bound to `Cargo.toml`'s declared version and checked by
  `reference-check`. **MSRV stays at `1.85`** — this release does not raise it.

### Fixed

Nothing user-facing beyond the additions above.

### Breaking change

**All three changes below are API breaks. None is a format break — no repository written by any
prior release becomes unreadable by `0.25.0`, and `0.25.0` reads every prior repository exactly as
before.** They matter to code that links against `prikk-object`/`prikk-store` as libraries, not to
repository content.

1. **`ObjectType::ProjectGenesis` removed** (`prikk-object`). `ObjectType::from_code(0x0A)` now
   returns a retirement error (`"object type code 10 is retired (formerly project-genesis) and
   must never be reused"`) instead of `Ok(ProjectGenesis)`. Breaks any downstream exhaustive
   `match` on `ObjectType`, and anything naming the variant directly. **No repository can contain
   a `0x0A` object** — no code path in any released version ever constructed one — so nothing on
   disk is affected.
2. **`RepositoryVerification::has_blocking_defect()` removed** (`prikk-store`). It reported only
   two of the nine conditions under which `prikk verify` actually refuses a repository, and its
   own documentation invited callers to treat it as the complete answer. **The remedy**: read
   `prikk verify --format json`'s `verdict.ok`/`verdict.failed_conditions` (new this release,
   above), or `prikk verify`'s own exit code, either of which reflects all nine conditions.
3. **`MergeEvidenceDisplayItem` gained three public fields** (`prikk-store`): `witness_kind`,
   `witness_path`, and `witness_node_id`. The struct is not `#[non_exhaustive]`, so any downstream
   construction of one by struct literal (rather than by reading a `prepare_merge_evidence` result)
   breaks.

## 0.24.0 — 2026-08-25

**A trust gap open since DC-63 is closed: an untrusted signer is now refused at `tag create`,
`branch create`, and `branch close`, not just at `seal`.** `verify` gained one more coverage
surface — locally-published `Tag` signatures, checked against the same maintainer trust policy
those commands themselves enforce. `Patch`'s schema drops `parent_patch_ids`, a field every
construction site has written as inert since it shipped.

**Everything else is gates, tests, and documentation.** This is predominantly an assurance
release — internal command/documentation binding, a release-compatibility gate, and a reduced
release-policy tool — not new product capability, and it is described that way rather than
inflated.

**Read the breaking change below before you author a patch under `0.24.0` and then try to read the
repository with `0.23.0`.**

### Added

- **`verify` gained a `LocalTagTrust` stage.** A locally-published `Tag`'s own MAINTAINER
  signature is now checked against the repository-local trust policy, the same one `053e442`
  (below) gates `tag create`/`branch create`/`branch close` on. **A received, not-yet-adopted tag
  is deliberately exempt** — its signature is the sender's, under a key this repository has not
  adopted; `sync adopt-tag` creates a local, receiver-signed tag from it, which then *is* checked.
  This is a different trust model from `verify`'s author-signature check (below): an explicit,
  operator-managed policy (`add_trusted_maintainer`/`remove_trusted_maintainer`), not
  trust-on-first-use pinning.

### Fixed

- **`tag create`, `branch create`, and `branch close` now refuse an untrusted signer.** DC-11
  required this and DC-63 adopted it in words, but not in code — the gap has been open since
  DC-63. `seal` already enforced it; these three commands now match.
- **`doctor --repair-main-ref`'s refusal message no longer names a stale version or an
  unreachable format-1 scenario.**

### Breaking change

**A repository written by `0.24.0` cannot be read by `0.23.0`. The reverse is not true —
`0.24.0` reads a `0.23.0` repository fine.**

`0.23.0` admits `Patch` envelope schema `1` only. `0.24.0` admits schemas `1` and `2`, and
**every patch `0.24.0` authors is written at schema `2`** — `parent_patch_ids`, inert since it
shipped (`Vec::new()` at every construction site, read nowhere), is retired outright rather than
carried forward as dead weight. A `0.23.0` binary reading a schema-2 `Patch` fails with
`format-2 patch does not accept envelope schema 2 (accepted: [1])`.

**There is no in-repository remedy.** Do not downgrade to `0.23.0` after authoring patches under
`0.24.0` — there is no repair path back, the same as `0.23.0`'s own `Tag` break one release ago.
If you need a repository `0.23.0` can still read, keep authoring it under `0.23.0`.

### Known limitation

- **`verify`'s author-signature check remains trust-on-first-use**: it proves the same author
  signed as last time, not who that author is on first contact. Unchanged by this release, and a
  different trust model from `LocalTagTrust` above.
- **`verify`'s `LocalTagTrust` stage covers locally-published tags only.** A received, unadopted
  tag is exempt by design.
- **No prikk release passes the DC-35 signer audit** — `release-signers.toml` is empty and
  fail-closed. Unchanged by this release.
- **"Two machines" is exercised as two repositories**, not two hosts — file-based and
  channel-agnostic, but no cross-host test exists yet.
- **Negotiation is branch-scoped.** `remotes/*` is excluded structurally; a tag's deletion and
  movement do not travel — only its creation and adoption do.
- **No discovery, remote identity, or remote-tracking semantics.**
- **Tag adoption resolves by scanning local blocks**, measured superlinear — 12.6 ms over 500
  blocks, 86 ms over 2000.
- **`seal`'s cost is unchanged: O(N) reads per call**, so building N commits remains O(N²) in
  total reads.

### Why

This release closes a real enforcement gap (`tag create`/`branch create`/`branch close` trusting
an unchecked signer since DC-63) and extends `verify`'s coverage to a surface that was previously
unchecked (`LocalTagTrust`), rather than adding product capability. `Patch` schema 2 removes a
field that has never done anything since it shipped, verified rather than assumed to be inert
(`f1528b8`'s completeness guard, below). No `MILESTONES.md` status-claim criterion changes state
in this release.

### Verified rather than assumed

- **RFC 114 Gate A's completeness guard was corrected from `ObjectType`-granular to
  pair-granular** (`f1528b8`) — a second schema on an already-vectored type previously passed
  silently, which is exactly the shape `(Patch, 2)` above takes. **Observed failing in both
  directions**: an unvectored pair added, and a vectored pair removed.
- **RFC 119 track C's release-compatibility gate (G1) was demonstrated with reverted code-path
  mutations**, not a one-time measurement — the declared-break path and the undeclared-break
  path were each shown to fail for the real reason before being reverted.
- **The five trust-gated surfaces this release did not touch — `seal`, `merge`, and `sync`
  `build`/`seal`/`adopt-tag` — gained their own caller-level negative controls** (`aa1b25d`),
  closing the last gap in trust-gate coverage: every trust-gated surface now has a control proving
  an untrusted signer is refused at that exact call site, not just somewhere upstream.
- **RFC 118's command-documentation join gate is bidirectional**: it fails if a real CLI command
  has no matching documentation, and fails if documentation describes a command that does not
  exist.

## 0.23.0 — 2026-08-23

**History moves between repositories.** `prikk sync` negotiates what one repository has that another
doesn't, moves it as an artifact file over whatever channel the operator already has, and the receiver
verifies every byte on arrival. Tags travel in that artifact and are adopted under the receiver's own
key. Anyone who upgrades also gets two things that were silently missing before: `verify` now checks
every AUTHOR signature in the whole repository, not just the ones it happened to look at, and `verify`'s
cost stopped growing faster than the repository does.

**Read the breaking change below before you tag anything on 0.22.1 and then upgrade.**

### Added

- **`prikk sync`** — the full negotiation loop: `summary` → `compare` → `have` → `build` → `accept` →
  `pending` → `seal`, over `PSYNCSU1`/`PSYNCHV1` negotiation artifacts and the `PEXCH002` exchange
  artifact. Nine subcommands in total, including `tags` and `adopt-tag <name>` (below). **Prikk does not
  move the bytes itself** — the artifact is a plain file; the operator's own channel carries it, and
  confidentiality is that channel's property, not prikk's.
- **Tags travel and are adopted under the receiver's own key** — `sync tags` lists what a repository has
  received; `sync adopt-tag <name>` creates a local, receiver-signed tag from one. A tag names a **patch
  set**, not a block, because blocks diverge by design even when two repositories hold the same history.
- **`verify` checks every reachable Patch's AUTHOR signature, repository-wide** — including history
  received from another party, which previously read `Unverifiable` forever. This is
  **trust-on-first-use**: it proves the same author signed as last time, not who that author is on first
  contact — see the [trust and threat model](./docs/src/reference/trust-threat-model.md).
- **The repository-format contract is explicit and gated.** What is frozen forever (the object-id
  preimage, each shipped `(object_type, schema_version)` pair's canonical encoding, the signature
  preimage, the algorithm identifiers) versus what may still change behind a documented, tested migration
  path is now a real contract, held by CI rather than by intention — a `CURRENT_FORMAT_VERSION` bump
  cannot pass without migration coverage.

### Changed

- **`verify` is linear in history length**, not superlinear — 27.04 ms at 160 blocks, ×1.97 per doubling,
  down from ×3.51 before this release. Held by a gate that fails if the cost regresses, not by a
  one-time measurement.
- **Bundle import accepts both `PBNDL001` and `PBNDL002`** on import, restoring a format-migration path
  an interim change had briefly severed.

### Fixed

- **Bundle export previously failed on a tag ref**, with a misleading message. It now resolves the ref's
  second hop correctly and exports the `Tag` object itself.
- **Bundle import validates the whole transported author-key set atomically**, before recording any of
  it — closes a partial-write hazard where a hostile or malformed import could leave some keys recorded
  and others not.
- **`import_bundle` and `accept_exchange_artifact` both validate closure completeness before any
  write** — an import naming an object it never actually ships (a missing blob, a missing block parent)
  is now refused outright, instead of being accepted with a dangling reference invisible to `verify`.
- **`merge-plan`'s `ConfluentSubset` action text no longer says merge execution is unimplemented** —
  DC-74 shipped it in 0.19.0; the message had never caught up.

### Breaking change

**A `Tag` written by 0.22.1 will not decode under 0.23.0, and the reverse is also true.** `TagPayload`
gained two fields — `patch_set_digest` and `patch_count` (RFC 117) — added **in place at
`schema_version` 1**, not as a new schema version. `0.23.0` reading a `0.22.1` tag fails with
`Tag missing patch_set_digest`; `0.22.1` reading a `0.23.0` tag fails with `unknown Tag field tag: 6`.

**This surfaces in `prikk verify`, not only `prikk tag list`.** A repository written by 0.22.1 that
contains any tag will not verify under 0.23.0, and the error reads as malformed data rather than a
version mismatch, because that is what the decoder's own refusal says.

Prikk has not yet been used to hold production history. On that basis the owner ruled `Tag`'s schema
window closed rather than adding a second live schema, the same way `RefState` carries two (open and
DC-61-closed).

**A repository written by 0.22.1 that already holds a tag cannot be repaired under 0.23.0.** There is no
`prikk tag delete`, and `prikk tag create` refuses outright when a tag ref of that name already exists —
so the old, now-unverifiable tag cannot be removed to make way for a new one in the same repository.
**If you have a repository from 0.22.1 with a tag in it and intend to keep using it, keep using 0.22.1
for that repository, or start a fresh repository under 0.23.0.** There is no in-place remediation today.

### Known limitation

- **No prikk release passes the DC-35 signer audit** — `release-signers.toml` is empty and fail-closed.
  Unchanged by this release.
- **"Two machines" is exercised as two repositories**, not two hosts — file-based and channel-agnostic,
  but no cross-host test exists yet.
- **Negotiation is branch-scoped.** `remotes/*` is excluded structurally; a tag's deletion and movement
  do not travel — only its creation and adoption do.
- **No discovery, remote identity, or remote-tracking semantics.**
- **Tag adoption resolves by scanning local blocks**, measured superlinear — 12.6 ms over 500 blocks,
  86 ms over 2000.
- **`seal`'s cost is unchanged: O(N) reads per call**, so building N commits remains O(N²) in total
  reads. `verify` is linear now; `seal` is a different command and this release does not touch it.

### Why

Four of the six status-claim criteria (`MILESTONES.md`) were met since 0.22.1 and none had shipped:
sync exists (criterion 1), the format-stability question is answered (criterion 2), `verify` is not
superlinear (criterion 3), and `verify` checks author signatures repository-wide (criterion 5). This is
the release that makes those real for anyone who installs it, not only for anyone reading `main`.

### Verified rather than assumed

- **Twenty-one distinct security refusals were recorded across RFC 115 and RFC 116's own stage reviews,
  each with an observed-failing negative control** — trust never expands on receipt (no artifact can
  cause a maintainer key to be adopted), every byte is verified on arrival, and the receiver seals only
  under its own key.
- **`crates/prikk-cli/tests/rfc116_sync_cli.rs` drives the whole sync loop through the binary alone**,
  asserting by reading the receiver's own ref tip back rather than trusting an in-process return value,
  and additionally runs `prikk verify` on both repositories after every sync and asserts both pass — the
  load-bearing claim, with its own negative control (planting a defect in material the sync itself
  created makes the assertion fail).
- **A dedicated gate fails if `verify`'s cost ever regresses to superlinear again**, rather than relying
  on a one-time measurement staying true.

## 0.22.1 — 2026-08-17

**Downloadable binaries for macOS and Windows, and a release page that tells you what changed.** No
product code changed in this release — only how it is distributed and described.

### Added

- **Prebuilt binaries for macOS (`aarch64-apple-darwin`) and Windows (`x86_64-pc-windows-msvc`)**,
  alongside the two Linux targets. Windows ships as a `.zip` containing `prikk.exe`; macOS and Linux as
  `.tar.gz`. Each archive still carries its own `.sha256` checksum and a `.build-info.txt` recording the
  exact toolchain and command that produced it.

  These are the two triples this project's CI actually exercises. `x86_64-apple-darwin` is deliberately
  **not** published: no build of it has ever run here, and shipping a binary whose platform has never been
  tested would be a claim we cannot support.

- **`cargo binstall prikk` now has something to fetch on all three platforms**, rather than falling back
  to a source build off Linux.

### Fixed

- **Release pages describe their release.** Every prikk release until now published the same static
  page, so a visitor could not tell what a version contained. Each release page is now assembled at
  publish time from that version's own `CHANGELOG.md` entry.
- **A false statement is gone from the release pages.** The static page claimed *"repository mutation is
  Linux-only project-wide"* — true when it was written, and false from 0.21.0 onward, which is to say it
  was wrong on the two release pages whose entire content was making mutation work on Windows. The
  platform list is now derived from the artifacts actually published, so that class of drift cannot
  recur.
- **The documentation badge** in `README.md` points at the documentation site.

### Known limitation

**macOS binaries are unsigned.** Gatekeeper will warn on first run; right-click and choose Open, or clear
the quarantine attribute with `xattr -d com.apple.quarantine <path>`. Notarization needs an Apple
Developer identity and is a stated gap for a future increment, not an oversight. This sits alongside the
release-authority position already published with every release: **no prikk release passes the signer
audit**, and a checksum proves integrity of transport, not authority of origin.

## 0.22.0 — 2026-08-17

**Windows catches up on two capabilities, and the durability claims made for it in 0.21.0 are now
tested rather than argued.** No repository format change, no command-surface change, nothing to do
before upgrading.

**If you use Linux or macOS, this release changes nothing you can observe.** Everything below is either
Windows-specific or internal. What you get is a more thoroughly tested implementation of what 0.21.0
already shipped — the Windows suite grew from 909 tests to 956 — and that is worth saying plainly rather
than dressing up.

### Changed

- **`prikk unlock` now reports real process liveness on Windows.** It previously returned *unknown* for
  every recorded process id, so recovering a wedged repository there meant deciding alone whether the
  process that left the lock was gone. It now answers, using the same asymmetry the other platforms
  use: a process that exists but cannot be queried is reported as **running**, because that is what
  "the operating system found something to check permissions against" means. **The check remains
  advisory** — trusted to refuse, never to authorise. A negative result is still not proof a lock is
  safe to clear.
- **Anchor identity uses Windows' 128-bit file identifier where the filesystem provides one.** The
  64-bit identifier this previously relied on is documented by Microsoft as *not unique on ReFS*, which
  is the filesystem behind Windows 11's Dev Drive — a location Microsoft recommends for source
  repositories. Filesystems that do not support the 128-bit form fall back to the previous behaviour,
  and the two forms cannot be compared against each other.

### Verified rather than assumed

None of this changes behaviour. It changes what is known about behaviour.

- **Crash-safety on Windows is demonstrated.** 0.21.0 shipped a durability implementation whose
  crash-safety rested on the code being correct. Fault injection is now wired into the Windows
  durability path, and every one of the nine controls has been observed to fail when the guarantee it
  covers is removed — which is the only way to show a durability test is testing durability.
- **All nine durability guarantees are classified per platform**, with either a demonstrated control or
  a specific stated reason none can exist. Two of them have no Windows equivalent at all, and the
  reference documentation now says which and why.
- **Two guards that protected nothing observable are now proven.** Both were found the same way: by
  disabling them and watching the test suite stay green.
- **Two internal methods were retired** — unreachable from any command, weaker on Windows than
  elsewhere, and therefore a documented guarantee nothing could rely on.

### Why

0.21.0 made Windows a mutating platform. That release named four places where Windows offered a
narrower guarantee than Linux or macOS. This release closes two of them and replaces argument with
evidence for the rest. **The remaining two are still named** in the
[platform support reference](./docs/src/reference/platform-support.md), including the resolution race
Windows cannot close by construction — it has no `openat` equivalent — and prikk does not claim
otherwise.

## 0.21.0 — 2026-08-16

**Windows becomes a mutating platform.** Until now prikk could only read a repository on Windows;
authoring, committing, and checking out required Linux or macOS. No repository format change, and no
action required for existing repositories.

### Added

- **Repository mutation on Windows.** The full `DurabilityContract` is implemented for Windows, so
  commands that write now run there. This is demonstrated rather than asserted: CI authors a repository
  on Linux, mutates it on Windows, and verifies it back on Linux, requiring the resulting object ids to
  be **byte-identical** to those produced by the same mutation on Linux. Prikk's central promise — that
  anyone can verify anyone's history — now holds across platforms by test, not by assumption.
- **A Windows test suite.** `cargo test --workspace` runs on Windows in CI for the first time. Windows
  had previously only been compiled, never exercised.
- **`prikk-ffi`**, an eighth published crate. It holds prikk's only `unsafe` code — two Win32 calls used
  to identify and follow a repository's anchor directory. Every other crate in the workspace forbids
  `unsafe` outright, and a release gate enforces that exactly one crate may hold the exemption.

### Changed

- **A replaced repository directory no longer redirects reads and writes.** If a repository's directory
  is renamed aside and a fresh one created at the same path, prikk previously followed the new directory
  on Windows — silently reading and writing an impostor while reporting success, including for objects,
  refs, and the write-ahead log. Prikk now retains a handle to the directory it validated and works
  against that object, so `.prikk` being moved is followed rather than lost, and replacing the worktree
  root is refused by the operating system outright. Linux and macOS were never affected.

### Windows limitations, stated rather than left to be found

`docs/src/reference/platform-support.md` carries these in full, with the reason for each.

- **`prikk unlock` gives no positive liveness signal on Windows.** Every stale-lock decision there rests
  on the operator. The check never authorises clearing, so this is safe — but it is materially weaker
  than on Linux and macOS.
- **A repository's directory cannot be renamed or moved while a prikk command holds it open.** This is
  the mechanism above, seen from the other side; it lasts one command, and prikk has no daemon.
- **Path resolution has a narrower guarantee.** Windows offers no way to open a child relative to a
  directory handle, so a concurrent process substituting a reparse point mid-walk is not provably
  defeated, as it is on Linux and macOS. An already-planted one is caught on every platform.
- **On ReFS — including Windows 11 Dev Drive — the 64-bit file index is not unique**, per Microsoft's own
  documentation. Prikk uses it as a confirming check rather than as the mechanism that decides where a
  write goes, which is why this weakens the diagnosis and not the guarantee.

### Why

Windows support was blocked for a year by a durability problem, not a porting one: prikk's
content-addressed storage created a new filename per object, and Windows has no equivalent of `fsync` on
a directory to make a new name durable. 0.20.0's container storage removed the requirement by making
appends to existing names the only durability-bearing write. This release is the port that became
possible once that was true.

## 0.20.0 — 2026-08-16

Storage rebuilt. **Every repository created by 0.19.0 or earlier must be re-imported.**

### Breaking

- **Repository format 6. Formats 1 through 5 are rejected at open**, each with an error naming the format
  found. There is no in-place migration and no read-only fallback for a superseded format. To carry work
  across: `prikk bundle export` on a version that still opens the old repository, then `prikk bundle
  import` into a new one. Editing `FORMAT` does not change the on-disk shape it describes.
- The format moved five times inside this release — 2→3 (object containers), 3→4 (ref containers), 4→5
  (trust containers, received-ref index, active ref metadata), 5→6 (compaction slots and generation
  logs). Prikk is early implementation software and has not committed to format stability; each bump was
  a deliberate decision that older repositories become unopenable.

### Added

- **`prikk compact`** reclaims dead records from the three containers that accumulate them — the ref
  pointer index, the received-ref index, and the trust policy container. `--plan-only` reports what a
  run would reclaim without writing. Targets are explicit; a bare invocation refuses rather than
  compacting everything. **Compaction refuses outright on a container with any damaged record** rather
  than compacting around it, because a refusal is recoverable and a deletion is not.
- **`prikk unlock`** recovers a repository wedged by a lock file left behind by a crash. A bare
  invocation lists what is held, with a best-effort liveness check of each recorded process id. Clearing
  requires naming one lock and confirming, or `--yes` for scripting. **The liveness check is advisory
  only**: it is trusted to refuse, never to authorise — a process that appears absent may not be, and
  clearing a lock that is still genuinely held would put two writers on one container.
- **`prikk trust maintainer remove`** revokes an adopted maintainer key. Revocation previously existed
  only as an undocumented hand-edit of `trust/policy.toml`; it now has a supported interface.

### Changed

- **Durability-bearing repository state lives in containers.** Objects, ref pointers, ref logs,
  received-ref pointers and trust material are now checksum-framed records appended into a fixed set of
  files, every name created at `init`. Nothing creates a name afterwards.
- **Corruption is isolated to the records it damaged.** A damaged record is named at its byte offset and
  the scan continues, rather than failing the whole container.
- **No durability-bearing write uses an atomic rename.** The two exceptions are rebuildable caches whose
  absence or corruption changes no result, and both are asserted by tests rather than described.

### Why

An object's identity is its content hash, so every write created a new directory entry — and making a
new directory entry durable requires an fsync on the parent directory, which POSIX provides and Windows
does not. Appending to a file that already has a name needs only content durability, which every
supported platform provides. This release moves durability-bearing state onto that footing so the
guarantee can be stated as a property rather than as a list of platforms that happen to pass.

**It does not enable Windows mutation.** It removes the obstacle. Windows remains read-only, unchanged
from 0.19.0; the implementation is targeted at 0.21.0.

## 0.19.0 — 2026-08-08

Merge. New CLI surface, additive object-format change, no existing object id moves.

**Added**

- **`prikk merge` executes a merge.** `merge-evidence` and `merge-plan` could report on one since
  DC-21/DC-25; nothing could apply one. `prikk merge --baseline-block ID --into REF --from REF` seals the
  other side's patches onto the target when `patch_algebra` proves the two sides confluent from a common
  baseline, and refuses cleanly — no object, WAL, or ref write — when it cannot.
- **A merge authors nothing.** Adopted patches are sealed **verbatim**: same canonical bytes, same
  `ObjectId`, same author signature. Nothing decodes, re-derives, or re-signs a patch. This works because
  prikk's operations are context-free — every operation names a stable `NodeId`, and `EditText` identifies
  its span by content anchors rather than position — so a patch from a divergent branch transports without
  transformation and its author's signature keeps covering it. The maintainer seals; nobody re-authors.
- **Merges are recorded structurally.** A merge seals as `BlockKind::Merge` naming both parents, a
  mainline pointer, and the baseline confluence was proven against. `prikk verify` **re-derives** rather
  than trusts that baseline, walking both parents' ancestries, and reports a divergence finding when the
  recorded baseline is not a genuine common ancestor of both.
- **Merging the same two branches more than once works.** The second merge's baseline is reachable only
  through the first merge's secondary parent, and its candidate set excludes patches the baseline already
  carries by adoption.

**Changed**

- `BlockPayload` gains two optional fields (canonical tags 6 and 7), written only when present, following
  `snapshot_blob_ref`'s established shape. **No existing object id moves** — every `Root` and `Normal`
  block encodes byte-identically to 0.18.4, and the DC-41 hash vectors and DC-55 reference implementation
  are unchanged.

**Known limitations**

- **Merge-base discovery is manual.** `--baseline-block` is explicit; nothing computes it for you. A
  baseline older than the true merge base is refused rather than mis-merged, though the message reports a
  conflict rather than naming the stale baseline.
- **`verify` confirms the recorded baseline is *a* common ancestor of both parents, not the *lowest*, and
  does not re-run confluence** — a merge is trusted on the maintainer's signature exactly as every other
  sealed decision is.
- **Conflict resolution does not exist.** Conflicts are detected and refused; resolving one is a separate
  capability, and a resolution is itself a patch somebody must sign.
- **`prikk verify` cost grows steeply with history length** — roughly cubic in sealed block count,
  measured at 34 s for 160 blocks. Pre-existing, not introduced here, and tracked in `FINDINGS.md`.
- Mutation remains Linux-only (read-only commands run on macOS and Windows).

## 0.18.4 — 2026-08-04

Correctness. No CLI surface change, no library API change, no format change.

**Fixed**

- **Every file rebuilt from sealed history came back at mode `0600`**, regardless of the mode it was
  authored with. `patch_replay`'s materialization pipeline carried no mode field at all — `apply.rs`
  discarded it outright and every write landed at `open_new_regular`'s hardcoded default. Long-standing;
  found by DC-73 while wiring `ChangePerm`, and fixed for `CreateFile` as a prerequisite rather than as
  adjacent cleanup, since both share one write path.
- **`checkout --patch-materialize` now replays `ReplaceBinary` and `ChangePerm`**, and **`rollback-draft`
  now inverts them.** Both were rejected outright before, so any rollback spanning a binary replacement or
  a mode change refused, and binary edits could not be reconstructed by independent replay.
- **Case-insensitive name collisions are rejected at creation** on branch refs, tag refs, and maintainer
  trust key ids (NFR-SEC-03). The trust-key case is the sharpest: on a case-insensitive filesystem,
  `Dev-Maintainer.pub` and `dev-maintainer.pub` collided, so a `required=N` maintainer threshold could
  silently drop to N-1 with no error anywhere.
- **Windows reserved names are rejected for maintainer trust key ids** — `CON`, `PRN`, `AUX`, `NUL`,
  `COM1`-`9`, `LPT1`-`9`.

**Recorded limitations**

- Collision folding is **ASCII-only**. Unicode NFC/NFD equivalence and locale-dependent case rules are
  **not** covered — `café` in two encodings still collides on macOS without being rejected. No Unicode
  dependency is permitted in `prikk-store` under DC-51's placement gate.
- Pre-existing collisions are **not** retroactively detected; the check applies at creation.
- Repository-path collisions are rejected at `seal`, not at `commit`, so a colliding `commit` appears to
  succeed and is refused later.
- `RenamePath` and `CreateSymlink` remain unimplemented — because **nothing authors them**, not because of
  the node model. Their deferral markers now say so.

**Release authority — unchanged from 0.18.1 through 0.18.3**

- Does **not** pass the DC-35 signer-authority audit and does not claim to. `release-signers.toml` is
  empty; no authority transaction was performed. The tag's OpenPGP signature is the maintainer's ordinary
  key, not allowlisted signer authority.
- Release evidence still does not describe the published binaries. Verify them by their published
  checksums and `.build-info.txt`.
- Prebuilt binaries remain Linux-only; mutation remains Linux-only (DC-37). Read-only commands are
  CI-verified on macOS and Windows.

## 0.18.3 — 2026-08-04

Portability, CI conformance, and documentation. No CLI behaviour change.

**prikk now runs off Linux — verified, not asserted**

- **Read-only commands execute on macOS and Windows** (DC-71). `verify`, `log`, `doctor`, `status`,
  `branch list`, `tag list`, and `checkout --plan-only` are exercised on both platforms by CI against a
  real repository, every push. `prikk-store` previously did not compile off Linux at all — inconsistent
  `#[cfg(target_os = "linux")]` gating on imports whose definitions were gated — contradicting DC-37's own
  design. 0.18.2's README claimed the opposite of what worked; that claim is now true.
- **Repository mutation remains Linux-only** (DC-37, unchanged). The full traced command set — 25 commands,
  15 read-only — is published at `docs/src/reference/platform-support.md`.
- Non-Linux I/O errors now name the path they were attempting, instead of a bare errno.

**Documentation**

- `branch create/close`, `tag create/list`, and multi-commit queuing are documented in the README for the
  first time, having shipped across DC-60, DC-61, DC-63, and DC-66.
- **`PRIKK_ACTIVE_PATCH_WARN` and `PRIKK_ACTIVE_PATCH_LIMIT`** (DC-57) are documented for the first time
  anywhere user-facing.
- Seven reference pages and DC-37 itself carried a "Linux is the only platform exercised by project gates"
  claim that was about mutation but read as blanket; all corrected.
- Every documented command in this release was verified by running it.

**Known gaps**

- `--help` documents `branch create <name>` and `tag create <name>`, but both require a **fully-qualified**
  ref (`heads/topic`, `tags/v1`). A bare name is rejected.
- `worktree-status` cannot run against an ordinarily-authored repository — it requires snapshot state no
  CLI command produces.
- Prebuilt binaries remain Linux-only (`x86_64`, `aarch64`); `x86_64-pc-windows-gnu` does not compile.
- NFR-PERF-01 remains unmet; commit cost still grows with repository size.

**Release authority — unchanged from 0.18.1/0.18.2**

- Does **not** pass the DC-35 signer-authority audit and does not claim to. `release-signers.toml` is
  empty; no authority transaction was performed. The tag's OpenPGP signature is the maintainer's ordinary
  key, not allowlisted signer authority.
- Release evidence still does not describe the published binaries — blocked behind DC-45's frozen baseline
  until the 0.19.0 cutover. Verify binaries by their published checksums and `.build-info.txt`.

## 0.18.2 — 2026-08-03

Packaging and documentation. No CLI behaviour, no library API change.

**Fixed**

- **The Quick Start failed at its first command.** `prikk init <path>` does not create the target
  directory, so the documented first-run sequence errored immediately with `i/o error: No such file or
  directory` and produced nothing. Corrected to `mkdir -p ./sample-repo && cd ./sample-repo` then
  `prikk init .`, and the whole sequence — commit, seal, log, verify, doctor — is now executed end to end
  rather than proofread. `prikk init`'s own behaviour is unchanged and tracked as a separate finding.

**Added**

- **Install without cloning.** `cargo install prikk` is now the documented install path; building from a
  clone is documented as the path for working *on* prikk.
- **Prebuilt Linux binaries** (DC-70). A tag-triggered workflow builds `x86_64-unknown-linux-gnu` and
  `aarch64-unknown-linux-gnu`, attaching a checksummed tarball plus a `.build-info.txt` per target
  recording the exact `rustc -vV`, commit, tag, and build command for third-party reproduction.
- **`cargo binstall prikk`** support via `[package.metadata.binstall]`.

**Release authority — unchanged from 0.18.1**

- This release does **not** pass the DC-35 signer-authority audit and does not claim to.
  `release-signers.toml` remains empty; no authority transaction was performed. The tag carries the
  maintainer's ordinary OpenPGP signature, which is **not** allowlisted signer authority.
- **Release evidence does not yet describe the published binaries.** The evidence schema models a single
  archive; extending it to N artifacts is blocked behind DC-45's frozen differential baseline until the
  0.19.0 cutover. Verify binaries by their published checksums and `.build-info.txt`.
- Both published targets are Linux. Repository *mutation* is Linux-only (DC-37).

**Known gaps** — unchanged from 0.18.1, plus:

- `x86_64-pc-windows-gnu` does not compile, contradicting DC-37's stated intent.
- The release workflow above runs for the first time with this tag.

## 0.18.1 — 2026-08-03

Packaging fix. **0.18.0 was tagged but never published to crates.io**; this is the version that ships.

- **Internal crate dependencies are now pinned.** `[workspace.dependencies]` declared each sibling crate as
  `version = "0"`, which `^0` resolves — so a published `prikk 0.18.0` would have accepted `prikk-store`
  **0.17.7**, allowing a 0.18 CLI to be assembled against a 0.17 store. Found by a `cargo publish --dry-run`
  pass before first publication: verification strips `path` and was compiling 0.18.0 sources against the
  previously published 0.17.7 crates, producing unresolved-import errors for symbols that exist locally.
- Sibling dependencies now pin `0.18.1` exactly. No source change; no behaviour change from 0.18.0.
- Pre-existing since the workspace was split — 0.17.x published the same way. It becomes consequential at
  0.18, the first release where the crates genuinely diverge (`RefState` schema 2, new store and object
  APIs).

The 0.18.0 tag is left in place and points at the release it described. It was never published.

## 0.18.0 — 2026-08-03

First release since 0.17.7 (129 commits). **Cut because 0.17.7 cannot edit the same text file twice** — a
long-standing defect in the core workflow, fixed here by DC-65. Minor rather than patch because the release
also adds new command surface and a new envelope schema.

**Correctness**

- **DC-65: repeated text edits.** Editing the same text file across two or more sealed commits failed with
  `baseline content Blob ... is missing`. `plan_edit_text` read a node's `blob_id` as a stored object, but
  `EditText` records a diff and never writes its derived content as a blob. Establishes the invariant that a
  node's `blob_id` is a **content identity, not necessarily a stored object**, and materializes on demand
  through replay — matching what the replay side always did. Verified across six sealed generations.
- **DC-61 N1: `branch close` fail-open.** A non-empty active WAL with missing or malformed ownership
  metadata permitted closure where every other publisher stops on the same integrity error.

**New surface**

- **DC-60, DC-61: branches.** `prikk branch create`, `prikk branch close`, and `prikk branch list --all`.
  Closure is not deletion — the pointer, history, and objects all stay, and reopening is an ordinary CAS
  update. Adds `RefState` envelope **schema 2** carrying a `closed` marker, emitted only when set so every
  existing ref-state ObjectId is unchanged.
- **DC-63: tags.** `prikk tag create` and `prikk tag list`, with kind-aware ref publication and verification.
- **DC-66: multi-commit queuing.** The active session holds N unsealed patches; `commit` no longer refuses
  on a non-empty WAL; `seal` batches the queue into one block. Queued commits chain — each authors against
  the previous one's state — so node identity holds across a queue.
- **DC-57: active-patch thresholds.** Warns at 800 queued patches and blocks at 1000, configurable via
  `PRIKK_ACTIVE_PATCH_WARN` and `PRIKK_ACTIVE_PATCH_LIMIT`. The block fires before any write, so a blocked
  commit leaves no partial state.

**Performance**

- **DC-56: changed-path index.** Commit no longer reads every file's contents; a cache under `cache_dir()`
  records per-path stat and content hash so unchanged files are skipped. Content-read cost fell ~20%.
- **DC-64: incremental baseline cache.** Commit no longer replays the whole lineage; it applies one block
  onto a cached predecessor, cutting the dominant cost (~370 ms to ~2.6 ms at 10,000 files). Both caches are
  rebuildable, never authoritative, and `verify` reports divergence for either.
- **NFR-PERF-01 is still not met.** Commit cost no longer tracks operations replayed, but `load`, `persist`,
  and `from_replay` remain proportional to live node count, so cost still grows with repository size.

**Assurance**

- **DC-55: SHA-256.** The first-party implementation is replaced by `sha2`, with the outgoing implementation
  retained test-only as a permanent differential reference.
- **DC-67: ordinary-use conformance suite.** Sequences of ordinary operations at N ≥ 3 through the compiled
  binary, each ending by rebuilding the worktree from sealed history and asserting byte-exact content — the
  axis the existing adversarial and structural coverage did not reach.
- **DC-59, DC-62: commit benchmark**, with wall-clock, memory, and consecutive-cycle axes.

**Release authority — read before relying on this release**

- **This release does not pass the DC-35 signer-authority audit, and does not claim to.** The committed
  release-signer set (`release-signers.toml`) is empty and fail-closed, so no release currently satisfies
  that gate. The tag carries the maintainer's ordinary OpenPGP signature, as tags through 0.17.7 do, but
  **that key is not an allowlisted release signer** — signature presence is not signer authority. Unlike
  those tags, 0.18.0 does not predate the policy, so this is stated here explicitly rather than covered by
  the pre-policy exemption in `docs/src/reference/release-compatibility.md`.
- No authority transaction was performed. Populating the signer set requires two distinct natural persons
  (`DC-35:219`) and remains outstanding.
- The default branch was not under observed branch-protection controls when this release was prepared.
- Accordingly: **verify what you obtain by content, not by release authority.** The repository's own
  object identity and `prikk verify` are the checkable properties here; the release channel is not.

**Known gaps**

- `checkout --patch-materialize` cannot replay `ReplaceBinary` or `ChangePerm`.
- No working-directory branch switch; every command resolves `--ref` explicitly.
- Repository format remains unstable. No compatibility is promised.
- NFR-PERF-01 (commit cost bounded independently of repository size) remains unmet — see Performance.

## 0.17.7 — 2026-07-13

DC-33: concurrency and locking reference.

- Adds `docs/src/reference/concurrency-locking.md`, an authoritative current-state reference for
  active-session locking, ref-specific publication locks, compare-and-swap behavior, narrow ref repair
  locking, stale-lock limits, and current concurrency non-goals.
- Documents the current lock primitive: local lock files created with exclusive file creation,
  fail-closed `LockConflict` behavior, fsynced lock files, best-effort parent-directory sync, and
  best-effort release on drop.
- Distinguishes lock-file conflicts from ref CAS baseline mismatches, including the different operator
  responses for `lock already exists` versus `ref CAS mismatch` failures.
- Connects the ref publication crash window between RefUpdate log append and pointer promotion to the
  narrow `doctor --repair-main-ref` missing-pointer repair path.
- Links the data-model, durability/recovery, integrity/recovery, repository-layout, and path-safety
  references to the new concurrency and locking reference.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, repository format,
  lock behavior, seal behavior, commit behavior, verification behavior, doctor behavior, trust policy,
  repair behavior, or release semantics are changed.

## 0.17.6 — 2026-07-13

DC-32: path and worktree safety reference.

- Adds `docs/src/reference/path-safety.md`, an authoritative current-state reference for repository
  path validation, snapshot manifest paths, checkout/worktree materialization safety, patch deletion
  safety, and worktree authoring safety.
- Documents the exact current `RepoPath` rejection set, including ASCII-only paths, top-level `.prikk`
  rejection, control-byte rejection, Windows reserved component basenames, duplicate paths, and
  case-insensitive collisions.
- Documents that materialization safety is conservative but check-then-write: it uses lexical
  root-containment and symlink-aware parent/target checks, but does not claim `openat`/`O_NOFOLLOW`,
  canonical realpath proof, or race-free protection under concurrent worktree mutation.
- Links README, checkout/worktree guides, the repository-layout reference, and the trust/threat
  reference to the path-safety reference.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, repository format,
  path validator behavior, checkout behavior, materialization behavior, worktree authoring behavior,
  trust policy, verification behavior, repair behavior, or release semantics are changed.

## 0.17.5 — 2026-07-13

DC-31: repository layout and authority reference.

- Adds `docs/src/reference/repository-layout.md`, an authoritative current-state reference for the
  initialized `.prikk/` layout, `.prikk/FORMAT`, persistent object directories, ref pointer/log paths,
  active-session paths, trust-store paths, and authority-vs-pointer/cache boundaries.
- Documents that `.prikk/FORMAT` is a current format gate, not a stable-format or migration guarantee.
- Documents that `cache/` and `quarantine/` are initialized but not current roots of trust, that
  `gc/` is not a current initialized directory, and that runtime files such as WALs, ref pointers, ref
  logs, trust policies, and maintainer keys are written by later operations rather than bare init.
- Links README, the data-model reference, durability/recovery reference, trust/threat reference, and
  signing setup guide to the layout reference.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, repository format,
  trust policy, verification behavior, repair behavior, or release semantics are changed.

## 0.17.4 — 2026-07-13

DC-30: key management and signing setup guide.

- Adds `docs/src/guide/security-setup.md`, a current-state operator guide for AUTHOR and MAINTAINER
  signing setup, environment key inputs, repository-local maintainer trust, and sensitive seed
  handling.
- Documents that Prikk currently has no key-generation or public-key-derivation command, that
  operators must obtain matched Ed25519 seed/public-key material externally, and that published sample
  seeds and keys are unsafe for real signing.
- Links README, the trust/threat reference, and the integrity/recovery diagnostics reference to the
  setup guide.
- Cleans public README and ROADMAP wording so durable docs do not direct readers to local scratch
  paths.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, repository format,
  signing behavior, trust policy, verify behavior, seal behavior, or release semantics are changed.

## 0.17.3 — 2026-07-13

DC-29: verify and doctor integrity/recovery reference.

- Adds `docs/src/reference/integrity-recovery.md`, an authoritative current-state reference for
  repository verification and doctor diagnostics.
- Documents what `prikk verify` checks, what it does not prove, verify output and failure behavior,
  all six active WAL metadata states, the current doctor issue catalog, and narrow doctor repair
  boundaries.
- Links the data-model, trust/threat, durability/recovery, and rollback-draft verification pages to
  the integrity and recovery diagnostics reference.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, repository format,
  trust policy, verify behavior, doctor behavior, or repair behavior is changed.

## 0.17.2 — 2026-07-12

DC-28: durability and crash-recovery reference.

- Adds `docs/src/reference/durability-recovery.md`, an authoritative current-state reference for
  active-WAL persistence, WAL replay/tail handling, active ref metadata, seal publication flow,
  ref-pointer recovery, doctor repair limits, stale-lock limits, and deferred crash/platform
  evidence.
- Links the data-model and trust/threat reference pages to the durability and crash-recovery
  reference.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, repository format,
  WAL/ref/seal/verify/doctor behavior, or release semantics are changed.

## 0.17.1 — 2026-07-12

DC-27: patch algebra and merge-evidence concepts reference.

- Adds `docs/src/reference/patch-algebra.md`, an authoritative current-state reference for patch
  algebra, commutation, flat confluence, merge-evidence outcomes, reason codes, proof phases, and
  merge-plan status mapping.
- Links the `merge-evidence` and `merge-plan` guide pages to the concept reference, so command output
  terms such as `op_seq`, `pair_conflict`, `classification`, `Confluent`, and `ConfluentSubset` have a
  reviewed explanation.
- Adds visible claim-to-source anchors tying the reference to released DCs and implementation paths.
- Keeps the release documentation-only: no Rust code, CLI behavior, object schema, merge execution,
  merge-base discovery, persisted proof/witness objects, JSON output, or public Rust API stability is
  changed.

## 0.17.0 — 2026-07-11

DC-25: merge planning surface.

- Adds `prikk merge-plan`, a read-only planning classification over the existing explicit-input
  merge evidence path.
- Requires explicit `--baseline-block` plus exactly one left selector and one right selector from
  `--left-block` / `--left-ref` and `--right-block` / `--right-ref`.
- Shows submitted selectors, resolved target Blocks, operation counts, plan status, underlying
  evidence outcome/reason, action text, evidence item counts, and evidence items.
- Maps `Confluent` evidence to `ConfluentSubset`, explicitly avoiding a whole-merge or executable
  merge claim.
- Maps blocked evidence outcomes to `BlockedConflict`, `BlockedOrderedDependency`,
  `BlockedUnsupported`, `BlockedDeferred`, `BlockedNotConfluent`, `BlockedEvidenceFailure`, and
  `BlockedInvalidCandidate`.
- Keeps process success separate from plan status: a valid blocked plan is still a successfully
  produced plan, while invalid arguments, selector failures, ancestry failures, object failures, and
  ref failures remain command failures.
- Preserves the existing `prikk merge-evidence` command and shares its read-only selector/evidence
  boundary without changing its diagnostic meaning.
- Removes the temporary 0.16.1 FDD-00/FDD-04 compatibility pointer files after their contents moved to
  the authoritative mdBook reference pages in 0.16.1.

Still deferred: `prikk merge`, merge execution, automatic merge-base discovery, branch merge
semantics, branch publication, merge commits, multi-parent Blocks, active-WAL merge drafts, worktree
conflict materialization, conflict resolution UI, persisted plan/proof/witness/evidence objects,
path-scoped merge analysis, display-path filtering, JSON output, schema changes, patch-algebra crate
extraction, and public `prikk-replay` API stabilization.

## 0.16.1 — 2026-07-11

DC-26: documentation home correction.

- Moves the authoritative current-state data model reference into
  `docs/src/reference/data-model.md`, with the full reference body, public caveats, provenance, and
  visible claim-to-source anchor table rendered in the mdBook.
- Moves the authoritative current-state trust/threat reference into
  `docs/src/reference/trust-threat-model.md`, including the security-claim review discipline required
  for trust, threat, verification, signature, key-management, durability, platform-support, and
  production-readiness claims.
- Replaces `rfcs/fdds/FDD-00-DATA-MODEL.md` and
  `rfcs/fdds/FDD-04-TRUST-THREAT-MODEL.md` with temporary compatibility pointers for 0.16.1. They are
  scheduled for removal in 0.17.0 unless a later review extends the window.
- Updates README, ROADMAP, RFC index, and implementation status references so current-state
  architecture/concept documentation is book-owned, while `rfcs/` remains for design-process and
  genuine gating FDD material.
- Updates the documentation-reference backlog homes for TASK-06/07/08/10/12 to the DC-26
  `docs/src/reference/` model.
- Keeps the release documentation-only: no repository format, object schema, trust policy,
  verification, CLI behavior, or RFC lifecycle policy change is introduced.

## 0.16.0 — 2026-07-11

DC-23: public merge evidence UX stabilization, plus reviewed pre-release documentation work.

- Stabilizes `prikk merge-evidence` text output so selector summaries, resolved target Blocks,
  operation counts, full-report outcome, reason code, and item counts are easier to scan.
- Renders cross-side evidence items as explicit `cross:` blocks with separate `left[...]` and
  `right[...]` operation lines, replacing the ambiguous one-line `<->` form.
- Renders report-level items as `report:` without a fake operation label such as `report report`.
- Shows item counts as `items: N displayed of N`. DC-23 does not add display filtering, so the two
  counts are equal in this release.
- Preserves DC-22 command shape, selector semantics, exit-status behavior, read-only behavior, and
  privacy/redaction rules.
- Adds store-level coverage that pins distinct left and right operation summaries for cross-side
  evidence display items.
- Reorganizes the mdBook navigation and source tree by function, adds the `merge-evidence` command
  page, and adds a GitHub Pages workflow with mdBook metadata and ignored generated output.
- Adds current-state FDD and mdBook reference entries for Prikk's data model and trust/threat model,
  with inline public caveats and claim-to-source anchor tables.
- Keeps the DC-24 documentation scope non-behavioral: no repository format, object schema, trust
  policy, verification, CLI behavior, or release semantics change is introduced.

Still deferred: `prikk merge`, merge execution, automatic merge-base discovery, branch merge
semantics, branch publication, merge commits, multi-parent Blocks, active-WAL merge drafts, persisted
proof/witness/merge-evidence objects, display-path filtering, scoped/path-limited merge analysis,
worktree conflict materialization, JSON output, schema changes, trust-store enforcement changes,
patch-algebra crate extraction, and public `prikk-replay` API stabilization.

## 0.15.0 — 2026-07-11

DC-22: public merge evidence UX boundary.

- Adds `prikk merge-evidence`, a read-only public display over the DC-21 merge/conflict evidence
  report contract.
- Requires explicit `--baseline-block` plus exactly one left and one right selector from `--left-block`
  / `--left-ref` and `--right-block` / `--right-ref`.
- Resolves ref selectors through current local branch RefState validation and shows both submitted
  selectors and resolved target Block ids.
- Derives sealed candidate sequences by walking single-parent target ancestry back to the explicit
  baseline, failing closed on missing ancestry, multi-parent chains, cycles, or unreadable evidence.
- Keeps the surface non-mutating: no object writes, ref updates, WAL writes, merge commits, or
  worktree changes.
- Adds CLI regression coverage for stdout/stderr privacy and read-only behavior on both successful and
  failing command paths.

Still deferred: `prikk merge`, merge execution, automatic merge-base discovery, branch merge
semantics, branch publication, merge commits, multi-parent Blocks, active-WAL merge drafts, persisted
proof/witness/merge-evidence objects, worktree conflict materialization, JSON output, schema changes,
patch-algebra crate extraction, and public `prikk-replay` API stabilization.

## 0.14.0 — 2026-07-05

DC-21: merge conflict evidence contract.

**Release scope.** This release adds an internal, read-only merge/conflict evidence report contract
over the existing patch-algebra commutation and flat confluence analyzers. It introduces
reviewable outcome categories, release-stable diagnostic reason codes for tests/future display, required
baseline identity, sequence summaries, evidence-scope mapping, and privacy-preserving report entries.
Reason codes are diagnostic vocabulary, not persisted object schema.

- **Evidence report vocabulary.** Adds internal report types for `Confluent`, `Conflict`,
  `OrderedDependency`, `Unsupported`, `Deferred`, `NotConfluent`, `EvidenceFailure`, and
  `InvalidCandidate`.
- **Analyzer adapters.** Adds read-only adapters from pair commutation and flat two-sequence confluence
  results into merge evidence reports, preserving required sealed evidence failures and optional
  unsealed candidate failures as distinct public outcomes.
- **Privacy and determinism tests.** Adds focused tests for baseline identity, outcome mapping,
  evidence-scope mapping, deterministic item ordering, narrow `NotConfluent` handling, and report debug
  output that avoids raw text spans, replacement text, blob bytes, and absolute host paths.
- **Flatness diagnostic scope.** Current flatness violations use `SequenceInternalDependencyDeferred`
  as the release-stable diagnostic reason; a separate `flatness_required` reason code remains deferred
  until a later DC introduces a broader flatness-reporting surface.
- **Replay crate publication note.** `prikk-replay` remains internally scoped and non-stable as an
  external Rust API, but its manifest no longer disables crate publication so workspace release
  packaging can publish it consistently with the rest of the crates.

Still deferred: merge execution, `prikk merge`, branch merge, multi-parent Blocks, persisted
proof/witness objects, schema changes, worktree conflict materialization, public conflict UX,
patch-algebra crate extraction, and public `prikk-replay` API stabilization.

## 0.13.0 — 2026-07-05

DC-20: replay boundary stabilization.

**Release scope.** This release stabilizes the post-DC-19 `prikk-replay` boundary without adding CLI
behavior, object schema changes, repository layout changes, or new public APIs. `prikk-replay` remains
internally scoped; at the time of 0.13.0 it was publication-disabled in the manifest, and 0.14.0 later
removed that packaging block without stabilizing its external API. `prikk-store` remains the repository
integration crate.

- **Boundary documentation.** Updates `prikk-replay` docs to use version-neutral
  replay-boundary-stabilization wording and keeps public Rust items explicitly non-stable for external
  API purposes.
- **Compatibility-wrapper inventory.** Records `crates/prikk-store/src/node_lifecycle.rs` and
  `crates/prikk-store/src/path.rs` as retained compatibility surfaces, with semantic ownership in
  `prikk-replay` and no duplicate lifecycle/path implementation in the wrappers.
- **Lexical path boundary.** Keeps `RepoPath` lexical in `prikk-replay`; root joining for
  worktree/repository materialization is owned by `prikk-store`.
- **Focused tests.** Adds direct replay path tests and a store-owned root-joining test, keeping tests
  outside implementation files.

Still deferred: `text_span` extraction, patch-algebra extraction, store-backed resolver movement,
lifecycle-cache persistence movement, worktree extraction, public `prikk-replay` API stabilization,
and public merge, confluence, and conflict surfaces.

## 0.12.0 — 2026-07-05

DC-19: replay/lifecycle crate boundary.

**Release scope.** This release introduces `prikk-replay` as a workspace-internal semantic
replay/lifecycle crate and moves the node lifecycle substrate plus its direct tests out of
`prikk-store`. `RepoPath` moves with the lifecycle substrate as the minimal lexical path leaf required
by `NodeLifecycleState`, while `prikk-store` keeps compatibility wrappers and continues to own
repository layout, refs, WAL, active sessions, lifecycle-cache persistence, verification, doctor,
object storage, and store-backed resolver construction. This release still does **not** add CLI
behavior, object schema changes, text-span extraction, patch-algebra extraction, worktree extraction,
merge execution, public confluence APIs, persisted proof/conflict-witness objects, rollback refs,
rollback authorization, branch switching, key lifecycle, or sync behavior.

- **Workspace-internal replay crate.** Adds `crates/prikk-replay` as an internal/experimental crate
  during DC-19. It was initially publication-disabled in the manifest; 0.14.0 later removed that
  packaging block without stabilizing its external API. Its dependency tree is limited to
  `prikk-error`, `prikk-hash`, and `prikk-object`, with no `prikk-store` dependency.
- **Lifecycle substrate extraction.** Moves `NodeLifecycleState`, `LiveNode`, `NodeContent`,
  `Tombstone`, lifecycle validation helpers, and direct lifecycle tests into `prikk-replay`, preserving
  existing behavior and structured lifecycle errors.
- **Path leaf extraction.** Moves repository-relative lexical `RepoPath` validation into
  `prikk-replay` because lifecycle state stores paths. Filesystem layout, materialization policy, and
  worktree ownership remain in `prikk-store`.
- **Store compatibility bridge.** Keeps `crates/prikk-store/src/node_lifecycle.rs` and
  `crates/prikk-store/src/path.rs` as compatibility import modules so existing internal call sites and
  the public `prikk_store::RepoPath` surface continue through the new crate boundary.
- **Test and file-layout cleanup.** Moves the direct lifecycle tests into `prikk-replay` and splits
  them into focused test submodules under the project line-count and test-placement guidelines.

## 0.11.0 — 2026-07-05

DC-18: patch algebra commutation and confluence contract.

**Release scope.** This release adds an internal, library/test-only commutation and flat confluence
contract for the DC-16/DC-17 patch-algebra subset. Pair commutation now requires classifier
independence plus replay-both-orders proof, and two flat candidate sequences can be proven confluent
only when all cross-pairs commute and composed replay reaches the same authoritative lifecycle state.
This release still does **not** add CLI behavior, merge execution, persisted proof or conflict-witness
objects, object schema changes, public confluence APIs, rollback refs, rollback authorization,
multi-parent publication, semantic merge, or user-facing conflict resolution.

- **Replay-backed commutation.** Adds an internal replay oracle for candidate operation pairs, so
  `Independent` becomes usable commutation evidence only when both operation orders replay from the
  common baseline and yield identical lifecycle state without rewriting operation identity.
- **Flat confluence contract.** Adds internal two-sequence confluence analysis for flat candidate
  sequences, preserving sequence order, rejecting concrete ordered dependencies/conflicts, and proving
  final-state equality through composed replay.
- **Candidate evidence validation.** Validates candidate blob evidence needed by replay, including
  `CreateFile.blob_id` and `ReplaceBinary.new_blob_id`, with required sealed evidence failures surfaced
  as `EvidenceError` and optional unsealed candidate gaps remaining fail-closed as `Unknown`.
- **Evidence precedence hardening.** Confluence scans candidate sequences so sealed-candidate evidence
  errors are not hidden by earlier algebraic `Unknown` or deferred-operation results.
- **Module/test split.** Keeps patch-algebra implementation and tests split across focused files under
  the project line-count discipline.

## 0.10.0 — 2026-07-05

DC-17: patch algebra evidence contract.

**Release scope.** This release turns the internal patch-algebra classifier's evidence boundary into an
explicit store-backed contract. Classification now separates ordinary unsupported algebra from
repository evidence failures, carries required-vs-optional evidence scope through resolver calls, and
keeps conflict witnesses as internal diagnostics rather than public schema. This release still does
**not** add CLI behavior, merge execution, persisted conflict-witness objects, object schema changes,
production confluence checks, rollback refs, rollback authorization, semantic merge, or user-facing
conflict resolution.

- **Scoped evidence contract.** Adds internal `EvidenceScope`, evidence state, and evidence-error
  types so sealed-baseline and sealed-candidate facts fail as integrity errors while explicitly
  optional unsealed-candidate evidence can remain fail-closed as `Unknown`.
- **Store-backed resolver boundary.** Adds a read-only resolver that derives baseline text and create
  blob text from replay/lifecycle state plus validated object-store blob evidence, with no
  default-empty fallback for sealed baselines.
- **Classifier result split.** Pair classification now returns an integrity-aware result surface,
  preserving `Unknown` for unsupported or intentionally deferred algebra while surfacing corrupt,
  missing, malformed, or unreadable required evidence separately.
- **Evidence-backed relation coverage.** Pins same-node `CreateFile -> ChangePerm` ordering/conflict
  behavior and keeps create-before-content-mutation decisions tied to validated blob kind/text
  evidence.
- **Internal witness policy.** Removes loose expected/actual witness fields and keeps witness facts
  deterministic, internal, and test-stable without adding persisted or public diagnostic schema.

## 0.9.0 — 2026-07-05

DC-16: patch algebra foundation.

**Release scope.** This release adds an internal, library/test-only pair-classification foundation for
future patch algebra work. It defines and tests `Independent`, `OrderedDependency`, `Conflict`, and
`Unknown` pair classes, structured path effects including `required_free`, internal diagnostic witness
kinds, baseline preimage validation, and both-order replay oracles for every independent fixture. This
release still does **not** add a CLI surface, merge execution, persisted conflict-witness objects,
Patch/Block/RefState/RefUpdate schema changes, production confluence checks, rollback refs, rollback
authorization, semantic merge, or user-facing conflict resolution.

- **Internal pair classifier.** Adds the private `patch_algebra` module in `prikk-store` with
  crate-internal classifier types and fail-closed handling for unsupported/deferred cases. Rename,
  symlink, malformed, and insufficient-evidence cases classify as `Unknown` or `Conflict`, never
  silently skipped or treated as independent.
- **Baseline preimage validation.** `Independent` now requires each operation's own baseline preimage to
  be proven. The classifier checks baseline path occupancy for `CreateFile.required_free`, live
  path/kind/blob/mode for file deletion and mutation preimages, and text-span localization when text
  resolver evidence is required.
- **Create/mutate evidence boundary.** Same-node create-before-content-mutation ordering requires
  blob-kind/content evidence: `CreateFile -> ReplaceBinary` is ordered only when the created blob is
  proven binary, and `CreateFile -> EditText` is ordered only when the created blob is proven text and
  the edit localizes against that created content. Missing evidence remains `Unknown`.
- **Oracle-backed vectors.** Adds 24 patch-algebra vectors covering same-path create/delete
  dependencies, stale preimages, same-node mode/content interactions, same-node text non-independence,
  resolver-proven text cases, and operation-identity preservation without `op_seq` renumbering.
- **Release-gate cleanup.** Removes legacy test-only `unwrap()` usage that blocked
  `cargo clippy --workspace --all-targets -- -D warnings`.

## 0.8.0 — 2026-07-04

DC-15: active-session integrity and verification hardening.

**Release scope.** Repository health checks now report active-WAL ref metadata integrity explicitly,
rollback-draft append re-checks the target ref tip before writing, the ref publication primitive rejects
non-local branch refs at its own boundary, and signature key-id validation is shared by AUTHOR,
MAINTAINER, and trust-policy paths. This release still does **not** add rollback refs, rollback
authorization, AUTHOR trust-store enforcement, branch switching, multi-commit active sessions,
commutation, confluence, conflict witnesses, semantic merge, or new object schemas.

- **Active-WAL metadata diagnostics.** `verify` records whether active ref metadata is valid, missing,
  malformed, or stale relative to the active WAL. Non-empty WALs with missing or malformed metadata are
  active-session integrity issues; empty-WAL metadata debris is reported as a warning/local-debris
  condition.
- **Doctor diagnostics.** `doctor` surfaces non-empty-WAL metadata faults as error-severity issues and
  empty-WAL metadata debris as warning-severity issues without adding automatic metadata repair.
- **Rollback-draft freshness.** `rollback-draft --append-inverse` snapshots the published target tip
  before lock-free inverse planning, then re-reads the tip under the active lock and refuses to append if
  the ref changed during planning.
- **Ref publication boundary.** `RefStore::publish` now validates `heads/*` local branch refs directly,
  preventing lower-level publication of tags, remotes, rollback refs, or malformed branch names.
- **Shared signature input validation.** `Signature::signed_bytes` is fallible and validates key ids
  through the same ASCII/length policy used by AUTHOR signing, MAINTAINER signing, and maintainer trust
  policy loading.

## 0.7.0 — 2026-07-03

DC-14: arbitrary-span text direct inverse and rollback exposure.

**Release scope.** Supported arbitrary-span `EditText` operations now have
deterministic direct inverses. Inverse planning, rollback preview, rollback draft append, and rollback
draft verification can handle supported text edits by recomputing inverse anchors, duplicate index, and
`span_id` against post-forward text. This release still does **not** add rollback refs, rollback
authorization, AUTHOR trust-store enforcement, worktree rollback mutation, commutation, confluence, or
conflict witnesses.

- **Direct `EditText` inverse.** The shared text-span layer derives inverse records by localizing the
  forward span, applying the forward splice, selecting the exact replacement range in post-forward
  text, swapping old/replacement text, recomputing identity bytes, re-localizing the inverse to the
  exact intended range, and proving byte-exact recovery.
- **Rollback surfaces.** Existing `inverse-plan`, `rollback-preview`, `rollback-draft --append-inverse`,
  and `rollback-draft-verify` surfaces now accept supported arbitrary-span text edits while preserving
  fail-closed behavior for unsupported operations.
- **Rollback draft verification.** Verification compares canonical `PatchPayload` bytes, rejects
  normal-purpose drafts with byte-identical operations, rejects stale inverse identity bytes and
  generated presentation hints, rejects legacy marker-key rollback authority, and structurally requires
  rollback AUTHOR signatures to be Ed25519 records with 64-byte signature payloads. This remains a
  structural check, not AUTHOR trust-store or rollback-authorization enforcement.
- **Deep-review durability repairs.** Seal now refuses to create a Root publication when the target ref
  pointer is missing but ref-log history or a partial ref log exists. Retrying after a crash that
  published the current active WAL but did not drain active metadata now recognizes the already-published
  tip and drains the WAL/ref metadata without appending a duplicate ref update.
- **Pinned vectors.** Added replacement, insertion, deletion, repeated text, CRLF, UTF-8 widening,
  multi-hunk enclosing span, and same-node multi-edit reverse-order vectors.

## 0.6.0 — 2026-07-03

DC-13: non-default ref genesis.

**Release scope.** `prikk commit --ref heads/<branch>` can explicitly create an unborn local branch as
an independent Root history from the current worktree, and `prikk seal --ref heads/<branch>` publishes
that branch through the existing signed `RefState` / `RefUpdate` path. This release still does **not**
claim branch switching, branch copy/fork from an existing tip, merge-base semantics, branch deletion or
rename, tag or remote ref creation, rollback refs, multi-commit queued active sessions, or per-ref
active WALs.

- **Explicit unborn branch genesis.** A valid unpublished `heads/*` ref with no pointer and an absent or
  empty ref log authors against an empty baseline, so all worktree files become `CreateFile` records.
  Pointer absence plus non-empty, malformed, unreadable, or partial ref-log history remains
  recovery/corruption, not genesis.
- **Active-WAL ref ownership.** The active WAL now records `.prikk/active/default/ref-name` before the
  first WAL append. Non-empty WALs with missing, malformed, or mismatched ref metadata fail closed;
  empty WAL metadata debris is cleaned under the active lock. Seal holds the active lock through
  metadata validation, publication, WAL drain, and metadata removal.
- **`seal --ref`.** Seal can publish the queued active WAL to an explicit local branch ref and reports
  the actual advanced ref. A WAL authored for `heads/topic` cannot be sealed to `heads/main`.
- **Publication ordering.** Ref publication now journals the signed `RefUpdate` before pointer
  promotion under the ref lock, preserving recovery evidence for created refs.
- **Upgrade note.** Repositories upgraded with a pre-DC-13 non-empty active WAL that lacks ref metadata
  fail closed. Seal or clear active sessions before upgrading, or inspect the active WAL and metadata
  before retrying.

## 0.5.0 — 2026-07-03

DC-12: arbitrary-span text edits.

**Release scope.** Worktree text edits are authored and replayed as deterministic, content-anchored
arbitrary spans through the shared text-span identity primitives. This release still does **not** claim
commutation, confluence, conflict witnesses, multi-operation diff minimization, semantic merge,
rollback authorization, rollback refs, worktree rollback mutation, or arbitrary-span inverse/rollback.

- **Arbitrary-span authoring.** Modified existing `TextFile` nodes now author one deterministic
  enclosing `EditText` span instead of a whole-file span. Span selection uses byte LCP/LCS, widens to
  UTF-8 character boundaries, and derives anchors, `old_span_hash`, `dup_index`, and `span_id` through
  the shared `text_span` module.
- **Arbitrary-span replay/materialization.** Patch replay and patch materialization apply supported
  `EditText` records by resolving the live `node_id`, validating text preconditions, localizing with
  `locate_text_span`, and splicing with `splice_text`.
- **Pinned vectors.** Added DC-12 byte-level vectors for replacement, insertion, deletion, sub-character
  UTF-8 widening (`é` -> `è` and CJK), CRLF preservation, and multi-hunk enclosing spans.
- **Deferred inverse/rollback.** Inverse planning now fails closed on arbitrary-span `EditText` until
  the direct-inverse round-trip vector set lands.

## 0.4.0 — 2026-07-03

DC-11: publication signing and minimal trust store.

**Release scope.** Production publication objects (`Block`, `RefState`, and inline `RefUpdate`) now
carry real role-bound Ed25519 MAINTAINER signatures verified against a repository-local trust policy.
This is still not full PKI: no key rotation, revocation, expiration, thresholds above one, remote trust,
hardware signing, audit-plugin policy, or repository-format stability guarantee. Pre-DC-11 histories
sealed with `dev-placeholder-maintainer` are treated as pre-publication-trust artifacts and report
publication-trust failures under v0.4.0 verification.

- **Minimal trust store.** `init` creates `.prikk/trust/keys/maintainer/`; `prikk trust maintainer add`
  writes the single-key `required = 1` trust policy through the production path with strict validation.
- **Real MAINTAINER signing.** `seal --allow-no-audit` requires `PRIKK_MAINTAINER_KEY_ID` and
  `PRIKK_MAINTAINER_SEED`, verifies the signer key id and seed-derived public key against local trust
  before publication, and signs Block, RefState, and RefUpdate with role-bound Ed25519 signatures.
- **Publication trust verification.** `verify` checks trusted MAINTAINER signatures for reached Blocks,
  RefStates, and inline RefUpdates, reporting publication-trust failures separately from structural
  corruption. `doctor` diagnoses trust failures but does not auto-trust keys or repair signatures.
- **Compatibility.** `RefUpdatePayload.author_key_id` now records the real MAINTAINER key id, so new
  RefUpdate identities differ from placeholder-era output. Existing PATCH anchors are unchanged.

## 0.3.0 — 2026-07-02

DC-10: rollback-draft identity and AUTHOR signing.

**Release scope.** AUTHOR-role Patch signatures produced by production commands are real role-bound
Ed25519 signatures. Rollback drafts are identified by `PatchPurpose::RollbackDraft`, not by a reserved
AUTHOR key id, and `prikk rollback-draft --append-inverse` signs the draft Patch through the same
injected AUTHOR signer boundary used by worktree commits. This release still does **not** include
publication-grade MAINTAINER signing, trust-store enforcement, key management/rotation, rollback
authorization policy, or stable repository-format guarantees.

- **Rollback-draft purpose marker.** Adds an optional canonical Patch payload `purpose` field. The
  absent field decodes as normal Patch purpose, explicit default encoding is rejected, and
  `RollbackDraft` is pinned by a deterministic hard vector.
- **Real rollback-draft AUTHOR signatures.** `rollback-draft --append-inverse` now requires AUTHOR key
  material, marks the inverse payload as `PatchPurpose::RollbackDraft`, and signs the unsigned Patch
  object id with a real role-bound Ed25519 AUTHOR signature.
- **Purpose-based verification and history classification.** Active rollback-draft verification and
  sealed rollback history classification now inspect payload purpose, fail closed on malformed purpose
  encoding, and report the real AUTHOR key id instead of recognizing the old development marker.
- **Documentation and design records.** Adds DC-10 design and handoff updates, and updates rollback draft,
  sealed history, README, roadmap, and implementation-status documentation to describe the new release
  scope.

## 0.2.0 — 2026-07-02

DC-09 Phase 4.4: node-addressed worktree authoring, genesis first-commit, and role-bound Ed25519
`AUTHOR` signing.

**Release scope.** Node-addressed `prikk commit` patches are role-bound Ed25519 `AUTHOR`-signed. This
release does **not** include trust-store enforcement, key management, `MAINTAINER`/publication signing,
or publication-grade `rollback-draft` signing; symlink authoring is fail-closed; and whole-file reads are
subject to the current large-file limits. The repository format is not yet stable.

`prikk commit` consumes node-addressed worktree authoring (R1/R1R) and supports **genesis / first-commit**
on a fresh repository (4.4b): a never-published ref authors an empty baseline (all `CreateFile`), and seal
publishes a Root block, so `init → commit → seal` works end to end. The earlier layers (4.4-2c-*) remain
internal replay/cache plumbing. Identity anchors unchanged (empty-PATCH `510ab866…5157`, populated
`24031b48…c854`).

- **Release-prep — runtime PR-030-era string cleanup.** `prikk --version` now derives from
  `CARGO_PKG_VERSION` (was the stale `0.1.0-pr030` literal; now prints the crate version, e.g.
  `prikk 0.2.0`); the `checkout`
  mode-flag error and the `status` diagnostic line no longer reference PR-030; stale `PR-030`-prefixed
  module docs (CLI, store, rollback) reworded to describe current scope. No behavior change beyond the
  version string; PATCH-framing anchors unchanged.

- **4.4b P2-1 — CLI end-to-end genesis harness.** Adds `crates/prikk-cli/tests/genesis_end_to_end.rs`, a
  permanent integration test that drives the compiled `prikk` binary through `init → commit → seal → log →
  verify` on a fresh repository (asserts a two-operation genesis commit, a Root block at `update-seq: 1`,
  and clean verify). Guards the release-facing first-commit flow at the CLI boundary. Test-only; no behavior
  change; PATCH-framing anchors unchanged.

- **4.4b — genesis / first-commit authoring.** Enables `init → commit → seal` on a fresh repository.
  Worktree authoring now resolves its baseline through `resolve_worktree_baseline`: when the target ref is
  **published** it authors against replay-derived node lifecycle state (unchanged); when the ref has
  **never** been published it authors against an empty `NodeLifecycleState::new()` baseline, so every
  worktree file becomes a fresh node-addressed `CreateFile` (canonical order, CSPRNG-minted ids, normalized
  modes, real role-bound Ed25519 AUTHOR signature) — a baseline-selection change only, reusing the entire
  existing signed authoring path (review E3). Seal already publishes the first block as `BlockKind::Root`
  (empty parents, `update_seq = 1`, `previous_ref_state_id = None`); no seal change was needed. Genesis is
  selected **only** when the ref pointer is absent **and** the ref log is readable and empty; a missing
  pointer with any ref-log history — or an unreadable/partial log — is treated as corruption, fails closed,
  and points at `doctor` (never silently re-genesis; design §4, review E2). Genesis additionally requires an
  **empty active WAL** — no records **and** no trailing partial bytes (review E1 + 4.4bR P1b): a second
  `commit` before the first `seal` fails closed ("active WAL already contains patches on an unpublished ref;
  run `prikk seal`…"), and a trailing partial WAL tail fails closed pointing at `doctor --repair-wal-tail`,
  rather than authoring a duplicate or ambiguous genesis patch. Empty worktree, worktree symlinks/non-regular
  files, and invalid/non-UTF-8 paths remain fail-closed (genesis synthesizes no zero-operation patch).
  Genesis is **enforced** to the default `heads/main` ref (review Q2 + 4.4bR P1a): a first commit onto any
  other unpublished ref fails closed pending branch-creation design. The Root block inherits the existing
  `scaffold_state_root` pending the real state-Merkle design (review Q3). The active-WAL guard and the WAL
  append are held in **one critical section under the active-session lock** (4.4bR2): the whole
  `commit_worktree_changes_signed` path acquires `ActiveLock` before the guard and holds it through append,
  so concurrent commits cannot both pass the guard and append (the loser fails via lock conflict or the
  post-lock "seal first" guard). Seven new store tests (all-`CreateFile` genesis + real signature;
  empty-worktree, second-pre-seal-commit, missing-pointer-with-log, non-default-ref, and trailing-partial-WAL
  fail-closed; concurrent-genesis serializes to one WAL record); prikk-store 288→295. Identity-neutral to
  existing objects; PATCH-framing anchors unchanged.

- **4.4a-1 — production `NodeIdGenerator` (CSPRNG node-id minting).** Adds the fail-closed minting
  primitive that future worktree authoring will use to assign fresh node identities. A `NodeId` is an
  opaque 256-bit value drawn from the OS CSPRNG — never derived from path, content, operation
  position, timestamp, counter, or baseline state — because it must survive rename/edit/chmod/binary
  replacement and is part of the text `span_id` preimage. The entropy source and the trusted minter
  are deliberately separate (E1): a `NodeIdEntropySource` produces *candidate bytes* (production:
  `OsEntropySource` over `getrandom`), and `NodeIdGenerator` is the only minting authority — it
  constructs an id only through the canonical checked constructor `NodeId::try_from_bytes` (rejecting
  the reserved all-zero value) and rejects any candidate already in the baseline's complete known-id
  set via `NodeLifecycleState::contains_seen_node_id` (E2, over `seen_ids`). Retry is bounded (E3):
  on an all-zero or colliding draw it redraws exactly once, then fails closed with a structured
  `NodeIdMintError` (E4: `EntropyUnavailable` / `ZeroNodeIdDraw` / `NodeIdCollision`) — no weak/seeded
  fallback, no placeholder, no unbounded loop. **Dependency-map change:** `getrandom` is added to
  `prikk-store` only; `prikk-object` stays pure (no entropy/IO). Covered by seven generator tests
  (E5: deterministic nonzero emission; entropy failure; zero rejected-then-redrawn; repeated zero
  fails closed; baseline collision rejected-then-redrawn; repeated collision fails closed; minted id
  nonzero). Also folds in the 2c-4 carry-#1 `splice_text` invalid-range tests (E6: `start > end` and
  `end > text.len()` reject). Unwired: no command path or worktree authoring consumes the generator
  yet, and the four DEV-only worktree-authoring tests remain ignored pending the 4.4a-2 design pass.
  Identity-neutral; PATCH-framing anchors unchanged.

- **4.4a-2a — node-addressed worktree authoring (content operations).** Re-enables
  `commit_worktree_changes[_with_options]` to author node-addressed §9.3 content operations
  (`CreateFile`, `DeleteNode`, `EditText`, `ReplaceBinary`) against a baseline reconstructed from
  authoritative replay, replacing the prior fail-closed stub. Baseline policy is **Option A**: the
  baseline node lifecycle state comes only from `replay_derived_state` over the ref's node-addressed
  lineage (`resolve_node_lineage_bounds`); the snapshot manifest is never an identity authority, and a
  snapshot-only baseline (empty node state with a `snapshot_blob_ref`) **fails closed** (review E3).
  Existing paths resolve to their persisted `node_id` via the replay-derived `NodeLifecycleState`;
  existing-node `NodeKind` is **authoritative** — a `TextFile` modification authors a whole-file
  `EditText`, a `BinaryFile` modification authors kind-preserving `ReplaceBinary`, and a text↔binary
  transition fails closed (`UnsupportedKindTransition`, review E4). Fresh nodes are minted through the
  production `NodeIdGenerator` in **canonical create order** (candidates sorted by `RepoPath` bytes
  before minting, each inserted into a working `NodeLifecycleState` immediately so same-session draws
  cannot alias), making path→`node_id` assignment independent of filesystem traversal order (review
  E1). Operations are emitted in a **canonical order** (kind rank `DeleteNode` < `CreateFile` <
  `ChangePerm` < `ReplaceBinary` < `EditText`, then `RepoPath` bytes, then `node_id` bytes) before
  `op_seq` assignment, so patch identity does not depend on traversal/map iteration. All `EditText`
  span identity (anchors, `span_id`, splice, derived text blob id) is computed through the shared
  `prikk-store::text_span` module — no authoring-local span logic — so authoring and replay agree
  byte-for-byte (covered by an authoring↔replay symmetry test). Created files record a **normalized**
  canonical mode (4.4a-2aR): any executable bit set → `0o100755`, otherwise `0o100644`; symlink mode
  `0`; non-Unix defaults to `0o100644` (read/write/setuid/sticky bits and platform attributes are
  ignored). **Deferred to 4.4a-2b:** `ChangePerm` / mode-change detection for *existing* nodes (this
  increment preserves a modified file's baseline mode and emits no `ChangePerm`); the normalization
  rule it will reuse is the one ratified and landed here. Rename inference (moves author as
  delete+create) and symlink authoring (fails closed) also remain out of scope. The four previously
  DEV-only worktree-authoring tests are migrated to node-addressed `CreateFile` baselines and
  re-enabled (no `#[ignore]` remain), alongside witnesses for E1/E3/E4, deterministic patch identity,
  deletion, canonical mixed-operation `op_seq` ordering, created-file mode normalization (regular and
  executable), structured error classes, and authoring↔replay symmetry. The 4.4a-1 carry to remove
  `node_id_gen`'s module `#[allow(dead_code)]` is discharged now that the production path consumes the
  generator. Identity-neutral to existing objects; PATCH-framing anchors unchanged.

- **4.4a-2b — `ChangePerm` authoring (existing-node mode-change detection).** Completes node-addressed
  worktree authoring of the §9.3 mutation set by detecting permission changes on existing regular file
  nodes and emitting `ChangePerm`. Detection reuses the single `normalize_file_mode` rule landed in
  4.4a-2aR (no second normalization implementation): the worktree file's normalized canonical mode is
  compared against the replay-derived baseline node mode, and a difference emits exactly one
  `ChangePerm` with `old_mode` = baseline mode and `new_mode` = normalized worktree mode. Mode
  detection is independent of content, so a mode-only change authors a lone `ChangePerm`, while a
  content+mode change authors `ChangePerm` plus the content op; the existing canonical operation sort
  places `ChangePerm` before any `ReplaceBinary`/`EditText` (full kind order `DeleteNode` <
  `CreateFile` < `ChangePerm` < `ReplaceBinary` < `EditText`). Scope stays narrow (no rename
  inference, symlink authoring, or text↔binary transition): symlink nodes never reach mode detection
  (they live in the symlink baseline view and already fail closed), and symlink mode remains
  normatively `0`. New witnesses: mode-only → single `ChangePerm` with correct old/new modes;
  content+mode → `ChangePerm` before `EditText`; the mixed-operation ordering test extended to all
  five kinds (`[Delete, Create, ChangePerm, ReplaceBinary, EditText]`). Stale rustdoc/comments flagged
  in review (snapshot-baseline wording, "rule not yet ratified", `node_id_gen` "unwired") are
  cleaned. Identity-neutral to existing objects; PATCH-framing anchors unchanged.

- **4.4a release-prep (pass 1) — authoring path-handling hardening + threat-model delta.** Worktree
  enumeration now converts OS→repo paths **strictly**: a non-UTF-8 OS path fails closed at the
  conversion boundary (`to_str().ok_or(...)`) instead of being lossily replaced before
  `RepoPath::parse`, so identity-bearing paths never derive from lossy bytes (review N2). Added a
  binary content+mode witness (`ChangePerm` before `ReplaceBinary`, review N1) and a non-UTF-8
  path-rejection test. A threat-model delta for the `worktree → authoring → object-store blobs → WAL
  patch` data flow was produced against FDD-04 v1.3 (no new trust boundary or asset class; existing
  controls cover it; residuals flagged: author signing is a dev placeholder pending real AUTHOR-role
  signing, and symlink boundary-1 wiring when symlink authoring lands). Identity-neutral; PATCH-framing
  anchors unchanged.

- **4.4a R1 — role-bound Ed25519 AUTHOR patch signing.** Closes the release-prep-1 R1 residual: authored
  patches are no longer signed with a development placeholder. Signing goes through an injected
  `AuthorSigner` boundary (`author_signing.rs`): the authoring engine builds the role-bound preimage via
  `Signature::signed_bytes(Ed25519, Patch, <unsigned patch object id>, Author, <caller key id>)` and the
  provider returns the detached signature bytes. The production provider `Ed25519AuthorSigner` produces a
  real Ed25519 signature through `prikk-crypto`; the sole worktree-authoring production entry
  `commit_worktree_changes_signed` requires an injected signer, and tests use an explicit deterministic
  Ed25519 signer. (Scope: this covers the node-addressed worktree/commit AUTHOR path. The seal/publication
  MAINTAINER signing path is a separate role handled in a later phase and is not part of this claim.) A
  verification test proves the authored signature verifies against the signer's public key and fails if
  the object id, signer role, or key id changes (the algorithm negative is vacuous in v1 — `Ed25519` is
  the only `SignatureAlgorithm` — but the algorithm is bound in the preimage). Trust stores, key
  persistence/rotation, and signature policy remain out of scope (later phases). Identity-neutral to
  existing objects; PATCH-framing anchors unchanged.

- **4.4a R1R — remove the broken `commit --allow-empty` scaffold.** The `--allow-empty` empty-commit path
  built a **zero-operation** patch, which canonical encoding rejects ("patch operations must contain at
  least one operation") *before* signing — so it never produced a valid patch, and it was the last
  remaining AUTHOR placeholder-signature production path (`dev_author_signature` in `prikk-cli`). Because a
  zero-operation patch is not representable and cannot be signed, the scaffold could not be converted to
  real signing; it is removed instead (`empty_patch_envelope`, the `--allow-empty` flag, the `CommitMode`
  enum, and the placeholder helper are deleted). `prikk commit` now always authors a node-addressed patch
  from the worktree (`--from-worktree` accepted as a no-op for compatibility) with a real role-bound
  Ed25519 AUTHOR signature. This removes the AUTHOR placeholder from the `commit` path. (An AUTHOR-role
  marker remains on the rollback-draft path and is scoped in R1R2 below; the seal MAINTAINER placeholder is
  unaffected and remains a later-phase item.) Identity-neutral; PATCH-framing anchors unchanged.

- **4.4a R1R2 — rollback-draft AUTHOR signing scoped as internal (non-publishable).** Review R1R found a
  second AUTHOR-role placeholder: `rollback_draft.rs` signs the inverse Patch with
  `dev-placeholder-rollback-author` (a `SignerRole::Author` sha256 marker, not a real Ed25519 signature),
  on the `prikk rollback-draft --append-inverse` production path. Converting it to real AUTHOR signing is
  **design-blocked**: that key is a *load-bearing marker* — `rollback_verify` (`is_rollback_draft_envelope`,
  `verify_rollback_marker`) uses it to distinguish rollback-draft patches from ordinary authored patches in
  the active WAL. Signing with a real key would erase the marker and break rollback verification, and every
  clean replacement (a payload/precondition marker, an intent field — which the design mandates be
  advisory-only — or a WAL-record kind) is an identity-bearing/FDD-level decision, not a signature swap. So
  for this cut the rollback-draft path is **explicitly scoped as an internal development scaffold that is
  not publication-grade authoring**, per the review's accepted fallback. The accurate release-scope claim is
  therefore narrowed: node-addressed **worktree `commit`** patches are role-bound Ed25519 AUTHOR-signed;
  rollback-draft patches are an internal scaffold and are excluded from the publishable-authoring surface, as
  are MAINTAINER publication signing and trust-store enforcement. A proper fix (separate the rollback-draft
  marker from the author signature, then sign with the real key) is deferred to a design pass in the later
  crypto/policy phase. No code identity change; PATCH-framing anchors unchanged.

- **4.4-2c-4 — shared `text_span` module + public §5.1 golden vectors.** Promotes the
  identity-bearing §5.1 text-span primitives out of the replay module into a single shared
  `prikk-store::text_span` module — `TEXT_ANCHOR_WINDOW`, `anchor_hash`/`left_anchor`/`right_anchor`,
  `compute_span_id`, `occurrences`, `locate_text_span`, `text_blob_id`, the `TextSpanResolutionFailure`
  taxonomy, and a new **bounds-checked** `splice_text` (E1) — so authoritative replay and (later)
  worktree authoring compute the full `text → anchor-filtered localization → splice → BlobPayload(Text,
  new_text) id` chain through one implementation and cannot drift. Replay's `apply_edit_text` now calls
  the shared module; no §5.1 primitive remains in `replay.rs`. Lands public golden conformance vectors
  (`text_span/vectors.rs`, FDD-01 §5.1 naming) pinning literal anchor hashes, span ids, localized
  ranges, resulting text, and derived blob ids across boundary clamps, empty/zero-length insertion,
  overlapping occurrences, duplicate-raw/different-anchor and duplicate-anchor-filtered cases, plus
  `AnchorMismatch`/`NoMatchingSpanId` negatives. Pure move: existing replay EditText tests pass
  unchanged against the shared module; PATCH-framing anchors unchanged.
- **4.4-2c-3 — payload-retaining single-read lineage walk (E4).** The shared lineage walk now
  carries an associated `Block` type, so each lineage block is read **once** and the walk returns
  what it read: `ReaderLineage::Block = BlockPayload` (replay applies patches from the retained
  payload, no second `read_block`), `ResolverLineage::Block = Vec<ObjectId>` (provenance maps to ids
  for the window hash). This removes the prior ids-then-re-read double read, closing the file-backed
  concurrent-mutation hazard before any command-path consumer. The single shared walk rule
  (single-parent, cycle, terminus = horizon, apply order) and all acceptance/rejection behavior are
  unchanged. Witnessed by a counting-reader test (one read per lineage block) and a guard that
  panics on any second block read. Identity-neutral; anchors unchanged.
- **4.4-2c-2eR2 — baseline-mismatch classification (review erratum).** `certified_compared_cache`
  now binds the caller's intended baseline explicitly up front and returns
  `CacheCertificationError::BaselineMismatch` directly, symmetric with `HorizonMismatch`, instead of
  letting a caller/cache baseline mismatch fall through the validator as `CacheRejected`. Test
  updated to assert `BaselineMismatch`. Identity bytes unchanged.
- **4.4-2c-2eR — certification errata (review carry).** Folds review errata E1–E3 on the 2c-2e
  producers. E1: cache certification now returns a structured `CacheCertificationError`
  (`BaselineMismatch` / `HorizonMismatch` / `CacheRejected` / `ReplayUnavailable` / `ContentMismatch`)
  instead of flat integrity strings, so a future consumer can branch a droppable cache fault from
  authoritative-history unavailability; a `From<CacheCertificationError> for PrikkError` keeps the
  flattened boundary. E2: `certified_compared_cache` now binds the caller's intended
  `lineage_horizon_id` explicitly (fails closed up front) just as it binds the baseline. E3:
  documents that the compare certifies only the live/tombstone lifecycle state — `snapshot_blob_id`
  is **not** certified and must not back materialization acceleration without its own validation.
  Identity bytes unchanged; producers remain `pub(crate)` and unwired. E4 (double block-read
  stability before mutable file-backed command use) is carried as an explicit pre-command-path gate.
- **4.4-2c-2e — replay-derived state exposure + compared-cache wiring + unified lineage walk.**
  Adds the sanctioned producers `replay_derived_state` (rung 3: authoritative replay wrapped through
  `ReplayDerivedLifecycleState::from_replay`, which validates internal consistency before exposure)
  and `certified_compared_cache` (rung 4: validate → replay → full compare; the only cache-derived
  rung permitted to accelerate identity decisions, and only because it is proven equal to replay —
  never a root of trust). Unifies cache provenance and authoritative replay on a single lineage
  definition: both now walk via the shared `walk_single_parent_chain` over a `LineageBlockReader`
  seam (reader-backed for replay, parent-resolver-backed for provenance), so the two cannot drift on
  which blocks are in the window or in what order. Provenance's "genesis-before-horizon" and
  "horizon-not-genesis" failures now collapse to the single `HorizonNotInLineage` terminus rule
  (behavior identical — both still fail closed; only the message changed). Also folds review
  carry-forward C3 (symmetric saturating `right_anchor` arithmetic). Producers are `pub(crate)` and
  unwired by design.

- **4.4-2c-2d — EditText state effect (forward).** Replay now applies `EditText` exactly:
  materializes the node's current text (lazily, via a new blob-content resolver; cached per pass),
  localizes the span with the FDD-01 §5.1 64-byte anchor-filtered rule, splices in
  `replacement_text`, derives the new `BlobPayload(Text, new_text)` content id, and records it
  (`NodeLifecycleState::set_text_blob`), preserving `node_id`, path, and mode. Adds the structured
  `TextSpanResolutionFailed { node_id, span_id, reason }` class. **All** lifecycle-affecting
  operations now have exact effects — no operation maps to `UnsupportedLifecycleEffect`. The 64-byte
  anchor window is recorded in the FDD-01 §5.1 clarification note. Folds in the E1 carry-forward
  (`ReplaceBinary` old-side blob negatives).
- **4.4-2c-2c — ReplaceBinary state effect.** Replay now applies `ReplaceBinary` exactly: both
  `old_blob_id` and `new_blob_id` are resolved and required to be `BlobKind::Binary` (missing →
  fail-closed, non-binary → inconsistent), the live node must be a `BinaryFile` currently
  referencing `old_blob_id`, and its blob is swapped to `new_blob_id` with mode preserved (new
  `NodeLifecycleState::replace_file_blob`). Only `EditText` now remains fail-closed
  (`UnsupportedLifecycleEffect`).
- **4.4-2c-2bR — DeleteNode/RenamePath persisted old-state assertions.** Exact replay now verifies
  a `DeleteNode` record's full preimage (path, kind, blob/mode or symlink target) and a `RenamePath`
  record's `old_path` against the replayed live node before mutating — via new
  `NodeLifecycleState::delete_node_checked` / `rename_node_checked`. A record whose old-state
  assertion disagrees with replayed reality is rejected (`InconsistentLifecycleEffect`) rather than
  silently tombstoning/renaming from live state. Closes review P1-1/P1-2.
- **4.4-2c-2b — lifecycle state-effect interpreter (Create/CreateSymlink/Delete/Rename/ChangePerm).**
  Replay now applies exact existence/path/kind/mode effects into a `NodeLifecycleState`:
  `CreateFile` (node kind resolved from its blob via the real store-backed resolver — the explicit
  boundary where authoritative store access enters the trust ladder, E1), `CreateSymlink`,
  `DeleteNode` (tombstone recorded from the live node, so it carries post-mutation content/mode per
  O1), `RenamePath` (preserves `node_id`), and `ChangePerm` (new `NodeLifecycleState::change_file_mode`,
  exact mode, old-mode cross-checked). `EditText` and `ReplaceBinary` still fail closed
  (`UnsupportedLifecycleEffect`); node-lifecycle apply failures map to the new
  `InconsistentLifecycleEffect` class. The reconstructed state is still **not** exposed as
  `ReplayDerivedLifecycleState` and consumed by no caller (that is 2c-2e). Adds a malformed/wrong-type
  patch negative (E2).
- **4.4-2c-2a — authoritative lifecycle replay: lineage walker + dispatch skeleton.** Walks the
  v1 single-parent block lineage from a baseline back to a genesis horizon over the real object
  store, failing closed on missing/unreadable blocks, merge windows, cycles, and a genesis that is
  not the claimed horizon. Dispatches each block's patch operations; per the O1 ruling no state
  effect is implemented yet, so every operation fails closed (`UnsupportedLifecycleEffect`) and no
  `ReplayDerivedLifecycleState` is produced. Lands the structured replay error taxonomy (P2-3)
  ahead of any caller branching on it.
- **4.4-2c-1 — store-backed lifecycle resolvers.** Real implementations of the lifecycle-cache
  `BlockParentResolver` and `BlobKindResolver` over the object store (generic over
  `ObjectReader`). Closes P2-1: a missing or unreadable block is an error, never genesis — only
  a decoded `Block` with zero parents is genesis. A missing blob returns the fail-closed
  `Ok(None)` sentinel; a present-but-wrong-type object is an error. No replay, no cache use, no
  identity decision in this increment.

## 0.1.3 — Documentation / release hygiene

Documentation-only release. No source code change; identity anchors unchanged
(empty-PATCH `510ab866…5157`, populated `24031b48…c854`).

- Replaced `README.md` (maintainer-updated).
- Folded the v0.1.2 release-note errata: the four ignored `prikk-store` tests are now
  explained as DEV-ONLY worktree-authoring checkpoint tests, and worktree-authoring re-enable
  is added to the carry-forwards.
- CHANGELOG hygiene: removed a duplicate top heading and consolidated the v0.1.2 sub-slices
  under a single `0.1.2` release heading.

## 0.1.2 — DC-09 Phase 4.3 / 4.4 internal node-model groundwork

Internal/unwired node-model groundwork: store decode-model promotion, the node-lifecycle
substrate, and the lifecycle-cache trust ladder. Not consumed by any command path; identity
anchors unchanged.

### Phase 4.4 step 2b.2R-2 — create_node nonzero guard

Pre-threading substrate hardening from the 2b.2R review (P2): `NodeLifecycleState::create_node`
now rejects the reserved all-zero `node_id` at the central node-introduction boundary,
matching `seed_live_node` / `seed_tombstone`, instead of relying on decode/generator
correctness. Validation-only; both anchors unchanged. Test: `create_node_rejects_all_zero_node_id`
(restoration-equivalent re-create with a nonzero id continues to clear the tombstone).

### Phase 4.4 step 2b.2R — live/tombstone overlap closure

Closes a substrate P1 found in the steps 3–4 review: `NodeLifecycleState` could hold a node
as both live and tombstoned after delete → restoration-equivalent re-create, which violated
the cache's no-overlap invariant and would make replay-and-compare reject a correct post-
restore cache. Model/validation correction only; both anchors unchanged.

- `create_node` now clears any tombstone for the node on a restoration-equivalent
  reintroduction, so live and tombstone sets stay disjoint (no-op for a fresh node_id).
- `NodeLifecycleState::validate_internal_consistency` now rejects any node_id present in both
  the live and tombstone sets.
- `ReplayDerivedLifecycleState::from_replay` now returns `Result` and validates internal
  consistency, so the compared rung cannot certify against a malformed reference state.
- Tests: substrate `create -> delete -> restore` leaves the node live with no overlap and
  passes consistency; a post-restore baseline cache (node live, no tombstone) compares equal
  to the replayed state.

### Phase 4.4 step 2b.2-3/4 — replay-derived + compared rungs

Adds the top trust rungs and the decisive right-provenance/false-tombstone guarantee. Still a
private, unwired slice — no apply/seal/verify path consumes a cache. Additive; both anchors
unchanged.

- **`ReplayDerivedLifecycleState`** — an authoritative replay-derived `NodeLifecycleState`
  bound to a baseline. Must be produced only by authoritative replay over the walked chain;
  the real producer arrives with threading, so this slice constructs it via `from_replay`.
- **`ComparedLifecycleCache`** — a validated cache **proven equal** to authoritative replay
  for the same baseline. `from_validated_and_replay` checks the baseline matches, rebuilds a
  `NodeLifecycleState` from the validated cache, and requires it to equal the replayed state.
  This is the only cache-derived rung that may participate in restoration-equivalence /
  `node_id` reuse decisions once wired — and only because it equals replay.
- **Decisive guarantee:** a cache with correct provenance but false live/tombstone contents
  is rejected — the rebuilt state will not equal the replayed state (test:
  `compared_rejects_false_tombstone`).
- **P2-2 closed:** `ValidatedLifecycleCache::from_decoded_for_baseline` binds a cache to the
  caller's intended baseline, so a cache valid for one checkpoint cannot be accepted where a
  different baseline was meant.
- `NodeLifecycleState` now derives `PartialEq`/`Eq` for the replay comparison.
- Carry-forwards still open: P2-1 (real store resolver must distinguish a missing/unreadable
  block from genesis — applies when the real resolver lands in threading) and P2-3 (structured
  error taxonomy before recovery/doctor branches on classes).

### Phase 4.4 step 2b.2-2 — walked-chain provenance

Makes lifecycle-cache provenance **operational**: the `replay_window_hash` is recomputed
over the actually walked single-parent block chain, never over cache-supplied data. Still a
private, unwired slice — no apply/seal/verify identity decision uses a cache. Additive; both
anchors unchanged.

- **`BlockParentResolver`** — a `block_id -> Vec<ObjectId>` seam (parents in seal order;
  empty at genesis), mirroring `BlobKindResolver`. Keeps the walk testable without a store
  handle; the real `Block`-reading resolver arrives with threading.
- **`DecodedLifecycleCache::verify_window_against_chain`** — walks `baseline_block_id` back
  to `lineage_horizon_id` over single-parent links and recomputes the window hash from the
  walked chain. Fails closed on a merge (multi-parent) block, a cycle, reaching genesis
  before the claimed horizon, a horizon that is not repository genesis (v1 adequate-horizon
  rule), or a hash mismatch.
- **`ValidatedLifecycleCache::from_decoded`** now also runs provenance verification (it takes
  both a blob and a block-parent resolver), so the `Validated` rung means structural +
  operational-provenance + blob-kind verified — design-v3's definition — and cannot exist
  with merely syntactic provenance.
- Tests: matching walked chain accepted; window-hash mismatch, merge block, non-genesis
  horizon, cycle, and genesis-before-horizon each rejected.

### Phase 4.4 step 2b.2-1 — blob-kind verification + Validated rung

Opens 4.4-2b.2 proper with the first blob-kind verification step and the first trust rung.
Still a private, unwired codec/import slice — no apply/seal/verify identity decision uses a
cache. Additive; both anchors unchanged.

- **`BlobKindResolver`** — a small `blob_id -> Option<BlobKind>` trait. `Ok(None)` means the
  blob is absent/unreadable and fails closed. Keeps verification testable without a store
  handle; a real store resolver arrives with the threading slice.
- **`ValidatedLifecycleCache`** — the first trust rung: a `DecodedLifecycleCache` whose every
  file entry's `NodeKind` has been checked against the referenced blob's `BlobKind`, reusing
  the canonical `NodeKind::from_file_blob_kind` rule. `from_decoded` **re-runs structural
  validation itself** (the input is not trusted to have come from `decode`, since fields are
  `pub(crate)`), then verifies blob kinds; a missing blob, a kind disagreement, a `SNAPSHOT`
  blob, or a resolver error fails closed. It is documented and structured as **not authority**
  for `node_id` reuse or restoration-equivalence — there is no method that yields such a
  decision; those wait for the replay-derived / replay-compared rungs.
- Tests: structural-invalid input rejected even when blob kinds resolve; Text and Binary
  matches accepted; Text↔Binary disagreement rejected; `SNAPSHOT` blob rejected; missing blob
  rejected; tombstone blob-kind mismatch rejected; resolver error propagated fail-closed.
- Review follow-ups: added explicit tombstone kind/content production-encode negatives (N1);
  verified `read_enum_u16` guards the wire type exactly once — the apparent double was two
  distinct call sites (node_kind tag 3, parent_policy tag 4), nothing to remove (N2).

### Phase 4.4 step 2b.2 — lifecycle cache codec hardening

Corrective patch opening 4.4-2b.2, closing the 4.4-2b.1 review errata. Validation-only;
no new data, no wiring into replay; both anchors unchanged.

- **P1 — production `encode()` validates before writing.** `encode()` now runs the same
  structural/cross-set `validate()` as `decode()` before serializing, so an internal
  caller cannot persist a cache the importer would later reject. `validate()` is now
  **structurally equivalent** to the decode path: beyond schema/policy/sorting/uniqueness
  and `seen_ids == live ∪ tombstoned`, it rejects the reserved all-zero `node_id` in live,
  tombstone, and `seen_ids` sets and rejects any kind/content discriminator mismatch,
  reusing the substrate's `ensure_node_id_nonzero` and `validate_kind_content_shape`
  (promoted to `pub(crate)`) rather than a parallel rule. The raw serializer is private and
  reachable in production only through the validated `encode`; a `#[cfg(test)]`
  `encode_unchecked` is used to craft malformed fixtures for decode negatives. Production
  encode is proven to reject unsorted live entries, a `seen_ids` mismatch, merge policy,
  all-zero ids (live/tombstone/seen), and file↔symlink kind/content mismatches.
- **P2-1 — non-canonical TLV tag order rejected.** Decode now requires nondecreasing field
  tags at both the top level and inside each node record (repeated tag 10/11 entries still
  allowed in-region), so a persisted cache has one canonical byte form. Tests cover a
  header field and a node-record field presented out of order.
- **P2-2 (error taxonomy)** remains a message-class mapping for now, per the review — to be
  promoted to a structured class before any recovery/doctor path depends on the outcomes.

### Phase 4.4 step 2b.1 — lifecycle cache codec

Adds the persisted lifecycle-cache wire format and its decoder/importer
(`lifecycle_cache`), a derived, rebuildable accelerator for `NodeLifecycleState`. Per
design v3 §0 the decoded value is **not validation authority**: it cannot seed a
`node_id`-reuse decision. Additive and identity-neutral; not wired into replay; both
anchors unchanged.

- `DecodedLifecycleCache::{encode, decode}` over `PRIKK-NODE-LIFECYCLE-CACHE-v1\0` magic
  plus canonical `FieldRecord` TLV. Wrong/short magic is rejected before TLV decode;
  repeated live/tombstone entries use `record_list_item` (`0x21`) and an entry sent as a
  plain `record` (`0x20`) is rejected.
- Fail-closed structural + cross-set validation: unknown top-level/nested tags, duplicate
  singleton fields, file/symlink discriminator (files require `blob_id`+`normalized_mode`
  and forbid a target; symlinks require a target and forbid `blob_id`/field 5 even when
  zero), live entries strictly sorted by canonical `repo_path` with unique path and id,
  tombstones strictly sorted by raw `node_id`, `seen_ids` a multiple of 32 / strictly
  ascending / nonzero, no id both live and tombstoned, and `seen_ids == live ∪ tombstoned`.
- `compute_window_hash` fixes the exact `replay_window_hash` preimage
  (`PRIKK-LIFECYCLE-CACHE-WINDOW-v1 || u64be(count) || raw32(block_id)…`): deterministic,
  count-bearing, order-sensitive, domain-separated.
- Blob-kind verification, provenance-vs-baseline staleness, replay reconstruction, and
  replay-and-compare are deferred to the next slice; no `ValidatedLifecycleCache` /
  `ReplayDerivedLifecycleState` / `ComparedLifecycleCache` ladder is exposed yet, so no
  type here can be mistaken for replay-derived authority.

### Phase 4.4 step 2a — baseline seeding substrate

Adds the baseline-seeding API to `NodeLifecycleState` and closes the substrate-level
4.4-2 errata, so a baseline cache cannot inject node state an operation could not.
Additive and identity-neutral; both anchors unchanged.

- `seed_live_node` / `seed_tombstone` seed the live clean tree and the non-live
  lifecycle history (`seen_ids` + `latest_tombstone_by_id`) needed for
  restoration-equivalence across a snapshot boundary. Both reject the reserved
  all-zero `node_id` (erratum P1-3), validate the kind/content discriminator through a
  shared `validate_kind_content_shape` (erratum P2-2), and reject duplicate live ids,
  duplicate live paths, and tombstones for currently-live nodes.
- `validate_internal_consistency` now also requires every live and every tombstoned
  `node_id` to be recorded as seen (erratum P1-4, whole-state check).
- `rename_node` gains the same path-index lockstep guard as `delete_node` (erratum
  P2-1), failing closed rather than silently healing a desynchronised index.
- Tests raised to 24: cross-boundary restoration-equivalence accept and non-equivalent
  reject (the identity-resurrection case), all-zero seed rejection, duplicate id/path
  rejection, tombstone-for-live rejection, and seed kind/content rejection.
- Deferred to the next slice (cache format + threading): cache provenance/staleness
  binding (P1-1), the materialization-bytes vs lifecycle-identity payload split (P1-2),
  the symlink `normalized_mode == 0` parse check, and threading `NodeLifecycleState`
  through replay/inverse/rollback.

### Phase 4.4 step 1 — node lifecycle substrate

Introduces the node-aware replay substrate. Additive and identity-neutral: a new
isolated module with no changes to any object/payload/encode path; both identity
anchors are unchanged.

- Added `prikk-store::node_lifecycle`: a derived, rebuildable `NodeLifecycleState`
  (`live_by_id` / `path_to_id` / `latest_tombstone_by_id` / `seen_ids`) that is
  explicitly **not a root of trust** (FDD-02 §12). It centralises the node rules so
  replay/inverse/rollback cannot diverge on them: per-`CleanTree` live-node
  uniqueness, rejection of currently-live `node_id` reuse, restoration-equivalence of
  a non-live reintroduced `node_id` to its latest deletion preimage (kind, content
  payload, mode, path — non-liveness necessary but not sufficient, DC-09a §4), and
  `node_id` preservation across rename.
- Review errata: `create_node` fails closed on an inconsistent kind/content
  discriminator (symlink-as-file or file-as-symlink); the path index is keyed by the
  canonical `RepoPath`; `delete_node` enforces `live_by_id`/`path_to_id` lockstep; and
  a `validate_internal_consistency()` helper checks the live-node bijection (for
  assertions and the 4.6 deep-verify validator).
- 17 unit tests covering uniqueness, live-reuse rejection, restoration-equivalence
  (file accept plus blob/mode/path/kind-mismatch rejects; symlink target match and
  mismatch), kind/content discriminator rejection, rename id-preservation and
  occupied-target rejection, non-live delete/rename rejection, and the consistency
  helper.
- The module is `dead_code`-allowed at declaration: it is threaded into the replay
  pipeline in the next 4.4 step (which first settles how the clean-tree baseline
  carries node identity).

### Phase 4.3 — store decode-model promotion

Promotes the store patch decoder from a two-variant, path-keyed supported subset
into a typed node-addressed stream over all seven FDD-03 §9.3 operation kinds.
Identity-neutral: the empty-PATCH anchor and populated framing vector are unchanged.
Applies design-review errata P1 (decode success must not imply apply support) and P2
(retain validated `op_seq`).

- Replaced `SupportedPatchOperation` with `DecodedPatchOperation { op_seq, kind }` and a
  seven-variant `DecodedOperationKind` (plus a discriminated `DecodedDeletePreimage`),
  and renamed `decode_supported_patch_operations` -> `decode_patch_operations`. Every
  well-formed §9.3 kind now decodes into its typed variant; symlink `DeleteNode` and the
  four other node-addressed kinds are no longer rejected at decode time.
- Added `ensure_apply_supported` as the single apply-support gate (erratum P1): decode
  is structural, applicability is a separate decision. Audited all callers — `patch_replay`
  apply and `patch_inverse` derivation gate before matching; `rollback_verify` now gates
  each decoded operation explicitly rather than relying on decode success to prove
  replayability.
- Retained validated `op_seq` in the decoded wrapper (erratum P2).
- Migrated decode tests: malformed/oneof/all-zero-`node_id`/wrong-wire negatives remain
  decode errors; each of the seven well-formed kinds asserts its typed decoded variant
  **and full decoded field values** (review erratum E1, so 4.4 application can depend on
  them), and the not-yet-wired kinds assert `UnsupportedObjectType` at the apply gate.

## 0.1.1 Housekeeping

Repository structure and developer-ergonomics pass. No identity-byte or behavior
changes; the empty-PATCH anchor and populated framing vector are unchanged.

- Relocated `prikk-store` unit tests from the central `src/tests/` directory to the
  project-standard co-located layout: `src/<module>/tests.rs` (and
  `src/patch_replay/tests/` for the three patch-decode test modules). Shared fixtures
  and cross-module harnesses moved to a single `src/test_support.rs`.
- Added `rfcs/proposed/` with a node-model plan RFC capturing the deferred
  application work (4.3–4.6) and the tracked carry-forward items (symlink target
  validator, duplicate scalar-field rejection, preconditions).
- Aligned the workspace `Cargo.toml` version (`0.1.0` -> `0.1.1`) with the active
  CHANGELOG line.
- Made the worktree-patch test module pass the CI clippy gate
  (`cargo clippy --workspace --all-targets -- -D warnings`): targeted
  `#[allow(clippy::indexing_slicing)]` on the four DEV-ONLY authoring-checkpoint tests
  (deliberate `Vec` indexing in assertions) and removed a needless borrow on a
  byte-slice literal.

## 0.1.0 DC-09 Phase 4.2

Operation-record identity reconciliation to FDD-03 §9.3 (code reconciliation effort,
architect-ratified across increments 4.2a–4.2e). Identity/read-validation surface
only; application of node-addressed operations is deferred to the node model.

- Reconciled all seven operation-kind payloads to their FDD-03 §9.3 records: `CreateFile`,
  `DeleteNode` (was `DeleteFile`), `EditText` (node-addressed, span-anchored, 9-field),
  `ReplaceBinary` (node-addressed), `RenamePath`, `ChangePerm`, `CreateSymlink` — all
  node-bearing records reject an all-zero `node_id` on encode and decode.
- Enforced the FDD-03 §9.2 operation-kind oneof on the read path (a record with more
  than one kind field is rejected as malformed, not decoded last-wins).
- Enforced the FDD-03 §9.2.1 `op_seq` canonical invariant on the read path
  (one-based, contiguous, unique, physical order == ascending `op_seq`).
- Added the `ReplaceBinary` binary-only blob-kind enforcement primitive
  (`ensure_blob_kind_is_binary`); wiring into real application is deferred to the node model.
- Retired the pre-FDD full-file `EditText` apply/inverse path and its worktree generation.
- **Worktree patch authoring (`commit --from-worktree`) is fail-closed in this snapshot**
  for create/delete/modify/text changes: every §9.3 mutation operation is node-addressed
  and requires node-id tracking and minting (deferred to increments 4.4/4.4a). This release
  does not support worktree authoring; replay of node-addressed operations is likewise deferred.
- Byte-level `(tag, value_type)` layout tests and read-side validator negatives added for
  every operation record; empty-PATCH anchor and the populated framing vector held throughout.

## 0.1.0 PR-030

Sealed rollback block/history classification after normal seal.

- Added sealed rollback block classification after rollback drafts are sealed by the existing seal path.
- `load_ref_history()` now reports `rollback_patch_count` and `is_rollback_block` for each history entry.
- `prikk log` now displays rollback block classification for sealed history entries.
- `verify_repository()` now counts sealed rollback blocks and sealed rollback-marked Patch objects.
- `prikk verify` now displays sealed rollback block and rollback Patch counts in addition to active rollback draft WAL records.
- Shared rollback Patch payload validation between active WAL verification and sealed Block/history classification.
- Fixed an obvious duplicate-parameter transcription defect in inverse planning source while touching rollback-adjacent code.
- Kept rollback-specific ref publication, rollback authorization, worktree rollback writes, arbitrary-span rollback, commutation, confluence, audit plugins, and sync deferred.

## 0.1.0 PR-029

Active rollback draft verification before seal.

- Added active rollback draft verification for the supported patch-operation subset.
- Added `verify_active_rollback_draft()` and `RollbackDraftVerification`.
- Added CLI command `prikk rollback-draft-verify [path] [--ref REF]`.
- Rollback drafts now use a dedicated development signature marker key: `dev-placeholder-rollback-author`.
- Repository verification now counts rollback draft WAL records and validates that rollback draft payloads decode under the supported replay subset.
- Kept seal publication, rollback refs, rollback authorization, worktree mutation, arbitrary-span rollback, commutation, confluence, audit plugins, and sync deferred.

## 0.1.0 PR-028

Conservative rollback draft append to an empty active WAL.

- Added conservative rollback draft append for the supported patch-operation subset.
- Added `append_rollback_draft()` and `RollbackDraftReport`.
- Added CLI command `prikk rollback-draft --append-inverse [path] [--ref REF] -m <message>`.
- Requires an explicit `--append-inverse` flag, a non-empty message, an empty active WAL, and no partial WAL tail.
- Appends a signed inverse Patch envelope to the active WAL only; ref publication remains the existing `seal --allow-no-audit` path.
- Kept rollback ref policy, authorization, worktree mutation, arbitrary-span rollback, commutation, confluence, audit plugins, and sync deferred.

## 0.1.0 PR-027

Non-mutating rollback preview for the supported patch-operation subset.

- Added non-mutating rollback preview for the supported patch-operation subset.
- Added `prepare_rollback_preview()` and `RollbackPreviewPlan`.
- Added CLI command `prikk rollback-preview [path] [--ref REF]`.
- Combines unsigned inverse planning with supported patch replay validation.
- Compares the current replayed target state with the latest snapshot baseline and reports `would-create`, `would-delete`, and `would-replace` file-level changes.
- Kept rollback refs, authorization policy, worktree writes, commutation, confluence, arbitrary-span rollback, audit plugins, and sync deferred.

## 0.1.0 PR-026

Read-only inverse planning for the supported patch-operation subset.

- Added read-only inverse planning for the supported patch-operation subset.
- Added `prepare_patch_inverse_plan()` and `PatchInversePlan`.
- Added CLI command `prikk inverse-plan [path] [--ref REF]`.
- Derives unsigned inverse Patch payloads for supported `CreateFile`, `DeleteFile`, `ReplaceBinary`, and full-file `EditText` operations.
- Reports an unsigned inverse Patch ID hint without writing or publishing it.
- Kept rollback refs, authorization policy, conflict witnesses, commutation, confluence, arbitrary-span inverse handling, audit plugins, and sync deferred.

## 0.1.0 PR-025

Opt-in full-file `EditText` generation from UTF-8 worktree modifications.

- Added opt-in full-file `EditText` generation from snapshot-baseline worktree modifications.
- Added `WorktreePatchCommitOptions` and `commit_worktree_changes_with_options()`.
- Added CLI support for `prikk commit --from-worktree --text-edits -m <message>`.
- Kept default `commit --from-worktree` behavior compatible: modified tracked files still emit `ReplaceBinary` unless text mode is requested.
- Text mode emits `EditText` only when both baseline and current file bytes are valid UTF-8; binary or invalid UTF-8 modifications fall back to `ReplaceBinary`.
- Added worktree patch tests for text edit emission and binary fallback.
- Kept arbitrary span discovery, text diff minimization, inverse, commutation, conflict witnesses, audit plugins, and sync deferred.

## 0.1.0 PR-024

Conservative full-file `EditText` replay for exact-span replacements.

- Added conservative `EditText` replay for full-file exact-span replacements.
- Added canonical decode support for `EditText` patch operations in the supported patch replay decoder.
- Added `full-file` anchor replay validation: current file bytes must be valid UTF-8 and must hash to the recorded `old_span_hash`.
- Split supported patch-operation decoding into `patch_replay/decode.rs` to keep the replay module within the project file-size guidance.
- Added a patch replay test for full-file text edit replay.
- Kept worktree text diff generation, arbitrary span discovery, inverse, commutation, conflict witnesses, audit plugins, and sync deferred.

## 0.1.0 PR-023

Explicit patch deletion planning and opt-in removal of files deleted by supported patch replay.

- Added a content-anchored text edit payload validation scaffold.
- Added fixed `TEXT_SPAN_HASH_BYTES = 32` and `text_span_hash(bytes)`.
- Added `validate_text_anchor_id()` for v1 anchor identifier validation.
- Changed `EditText.old_span_hash` to a fixed 32-byte value.
- Added tests for anchor validation, stable span hashing, and invalid anchor rejection.
- Fixed a replay-source transcription defect in the supported `ReplaceBinary` branch.
- Kept worktree text diff generation, text replay, inverse, commutation, conflict witnesses, audit plugins, and sync deferred.

## 0.1.0 PR-022

Explicit patch deletion planning and opt-in removal of files deleted by supported patch replay.

- Added read-only explicit deletion planning via `prikk checkout --patch-delete-plan`.
- Added opt-in deletion during supported patch materialization via `prikk checkout --patch-materialize-delete`.
- Deletion is limited to files explicitly removed by replayed `DeleteFile` operations.
- Deletion is refused unless the current worktree file bytes still match the operation's old Blob bytes.
- Arbitrary untracked files and modified deleted files are never removed.
- Added deletion planning/materialization tests and documentation.
- Kept general destructive pruning, text edits, renames, chmod, symlinks, merge/conflict algebra, audit plugins, and sync deferred.

## 0.1.0 PR-021

Opt-in supported patch replay materialization without destructive removals.

- Added opt-in supported patch replay materialization via `prikk checkout --patch-materialize`.
- Added `materialize_patch_checkout()` and `PatchMaterializationReport`.
- Reuses the PR-020 supported replay subset: `CreateFile`, `DeleteFile`, and `ReplaceBinary`.
- Writes only validated replay-result files through the same conservative materializer used by snapshot checkout.
- Refuses conflicting existing files and never deletes extra worktree files.
- Keeps destructive removal, content-anchored text edit replay, renames, chmod, symlinks, merge/conflict algebra, audit plugins, and sync deferred.

## 0.1.0 PR-020

Minimal worktree-to-patch draft generation for missing, modified, and untracked files, still without patch replay or full algebra.

- Added read-only supported patch replay planning via `prikk checkout --patch-plan`.
- Added `prepare_patch_replay_plan()` and `PatchReplayPlan`.
- Replays single-parent block chains from oldest to newest.
- Loads snapshot Blob baselines and applies supported `CreateFile`, `DeleteFile`, and `ReplaceBinary` operations.
- Verifies `old_blob_id` preconditions for delete/replace operations.
- Keeps text-span edits, renames, chmod, symlinks, merge/conflict algebra, and worktree writes deferred.

## 0.1.0 PR-019

Minimal worktree-to-patch draft generation for missing, modified, and untracked files, still without patch replay or full algebra.

- Added minimal worktree-to-patch draft generation from snapshot-baseline changes.
- Added `prikk commit --from-worktree -m <message>`.
- Emits file-level `CreateFile`, `DeleteFile`, and `ReplaceBinary` operations only.
- Writes Blob objects referenced by generated operations before appending the Patch envelope to WAL.
- Keeps rename detection, content-anchored text-span edits, patch replay, audit plugins, and sync deferred.

## Earlier PRs

See `rfcs/IMPLEMENTATION-STATUS.md` and `rfcs/done/PR-*-HANDOFF.md` for earlier implementation history.

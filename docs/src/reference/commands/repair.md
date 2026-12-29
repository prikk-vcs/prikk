# Commands: Check and repair

## `verify`

**`verify --format json` (`verify-report-v1`) carries the item-level facts the text prints.** Beside
`verdict`, `active_sessions`, `stages` and `unreached_objects` it carries these keys, each from the very structure the text line is
printed from:
- **`object_items`**: `{"scanned": N, "failed": M}` (the text's `object items: N scanned, M failed`).
- **`failed_objects`**: one entry per failed object, typed: `object_type`, `object_id` (the object's id when
  the record decoded far enough to have one, **`null`** when the container frame itself is unreadable),
  `locator` (a display-only container path with a byte offset, as the text prints it), `class` (`corrupt`, or
  `outside-version-rule` for a path this version's own rule refuses, which a newer `prikk` may have
  written), and `message` (display text; never the only field).
- **`unverifiable_author_signatures`**: the count the text prints, patches whose AUTHOR key id has no
  recorded key material (not a failure).
- **`block_seals`**: one entry per Block whose publication trust was checked (reached from committed state;
  an unreached Block is in `unreached_objects`): `block_id`; **`sealed_by`**, the MAINTAINER key ids the
  Block records, as recorded and never as trusted (the same field and the same function as `log --format
  json`'s `sealed_by`, so the two cannot differ, and it reads the same before and after `trust maintainer
  remove`); **`trusted_by`**, the one adopted key whose signature verified, or `null` (the text's `sealed
  blocks:` lists the blocks where it is not `null`; here a Block is one entry however many records hold it); and `sealed_by_signatures`, each signature's own
  outcome (`sound`, `unverifiable`, `invalid`, as `bundle preview` reports them), beside `sealed_by` and
  never inside it. So "how many of these blocks did key K seal" is a count over `sealed_by`, answerable
  before a removal and after it.
  **When the list is whole:** when `stages` reports `objects` as `evaluated` **and** `failed_objects` is empty,
  `block_seals` holds every sealed Block reached from committed state. A damaged Block is named in `failed_objects` and is
  not in the list, so a shorter list beside a non-empty `failed_objects` is that damage, not a missing seal. Both conditions are fields the document already carries. Held by `crates/prikk-cli/tests/verify_and_doctor/
  step0c_block_seals_whole.rs`: a sound repository (the list is `log`'s blocks), a damaged Block (3 listed become 2, a `block`
  in `failed_objects`), and one-byte damages to the block, RefState, patch, blob, index, ref-log, pointer-index and trust
  containers, where the list is whole in every row in which the two conditions hold.
- **`publication_trust_issues`**: the text's `publication-trust [code]` lines, typed: one entry per signature
  that did not count, `{"code", "object_type", "object_id", "key_id", "outcome"}`. `outcome` is
  one of **three** values: `unverifiable` (the key is not adopted here), `invalid` (the key is adopted and the
  signature does not verify: a forgery, or another maintainer using the same key id), or `unsigned` (the object
  has no MAINTAINER signature at all; its `key_id` is `null`). `unverifiable` and `invalid` are the values
  `bundle preview`'s `sealed_by_signatures` uses (which also has `sound`); **`unsigned` appears only here**.
  An issue about no object (an unreadable trust policy) has `null` object fields. `block_seals[].
  sealed_by_signatures[].outcome` is one of `sound`, `unverifiable`, `invalid` (an object with no signature
  has no entries there).
- **`sealed_path_collisions`**: one entry per distinct pair of paths that are one name under this version's
  Unicode case folding and normalization and are held by a sealed *tip*: `{"block_id", "first_path",
  "second_path", "blocks"}`, the paths escaped. A tip is a reached block no other block derives its state from,
  the state `extract`, `checkout` and `branch switch` would write. **`blocks` counts tips, not every block that
  holds the pair**: it is the number the way out acts on, because renaming one path and sealing again clears the
  warning for every tip it changes; an earlier block of a branch that has since renamed one of them is history
  and is not counted. `block_id` is the first such tip. A warning, never a failure (`verify` exits `0`).

**Which object each `sealed_by` lists.** `log` and `verify` list the **Block's** MAINTAINER signatures;
`bundle preview` lists the **delivered tip RefState's**. They are different objects and can differ: when
another signer's copy of a stored Block arrives it is merged as one superseding record carrying the union of
both signature sets, and the local RefState gains nothing. A Block stored twice that way is one entry in
`block_seals`, the current (latest) record's, and the text's `sealed blocks:` lists it once as well.

**More of `verify-report-v1`, always written** (the field-by-field contract is [JSON output](../json.md)):
- **`ref_publication_issues[]`**: `{"code", "ref_name", "message", "blocking"}`, every ref-publication finding the text prints. **A publication
  still in flight is `blocking: false`**: `verdict.ok` stays true and the exit code is `0` (the text prints `ref publication issues: 0` and the
  finding on its own line); a lead the publisher left behind is `blocking: true`.
- **`message`** on each `publication_trust_issues[]` item. The array keeps its meaning: every item blocks.
- **`ways_out[]`**: `{"kind", "message", "repair"}`, the way out of each finding the verdict fails on. `repair` is typed from the finding, never parsed
  from `message`: `{"action", "argv", "plan_first"}` with `action` one of `command`, `sound-copy`, `wait`, `manual`. **`argv` is `prikk`'s arguments
  only** (never a program name or a shell string), names no repository (run it in the one whose report it is) and is empty unless `action` is `command`; **`plan_first: true` means run it with
  `--plan-only` first**; `prikk` never runs a repair. **Neither adopting a key nor `seal` is ever an `argv`:** a trust decision and an authoring decision are a person's.
- **`warning_counts`**: one integer per kind of warning line the text prints, always all present (the keys are listed in
  [`verify-report-v1`](../json.md#verify-report-v1)); their sum is the number of `warning:`
  lines plus `signature-envelope` lines of the text.
- **`trailing_partial_bytes[]`**: `{"container", "bytes"}` for each container that ends in an incomplete record, the non-zero lines of the text.
- **`unreached_withheld`**: true exactly when the text withholds its list of unreached objects because a writer holds the active lock. Read the
  pair: with it true, `unreached_objects[]` can hold that writer's work in progress, not leftovers.
There is no severity in `verify`: `blocking` and `verdict.ok` are its decisions.

**Received history signed by a key this repository has not adopted is information, not a failure.** `verify` prints, **only when there is some**,
`received history signed by unadopted keys: N` and one `received-unadopted [PRIKK-TRUST-RECEIVED-UNADOPTED]: received history signed by <key>, which
this repository has not adopted, is not verified (…)` line per object and signing key, with the `prikk trust maintainer add` line that adopts the key;
`--format json` carries the same items in **`received_unadopted[]`** (`{"code", "key_id", "message", "object_id", "object_type"}`, always present, empty
when there are none; **never an item of `publication_trust_issues[]`, and no `repair` or `argv`**: adopting a key is a person's decision). The rule is
one: an object that **only `remotes/` refs reach**, signed only by unadopted keys. **Anything an open local ref reaches stays a failure** (what only closed
branches reach is noted as set aside, in `closed_branch_set_aside[]`): a
branch or a tag at that block (any ref that is not under `remotes/`) makes its `publication-trust` finding a failure again, and deleting that local
ref makes it information again. An object with no MAINTAINER signature, or signed by an adopted key whose signature does not verify, is a failure
wherever it is reached. **A block or ref-state stored more than once (a later record carries the signatures of the earlier, which is how a signature that arrived later is merged in) is judged at its latest record**, the one every reader sees: an earlier record that the later one replaced is not a finding, and a bad signature under an adopted key that the earlier record held is still reported, because the later record holds it too (0.70.0; before, `verify` judged every stored record and a record stored first from a damaged file failed it for good). A report whose only trust findings are `received_unadopted[]` items exits **`0`**; `doctor` prints each as an `info`, never an
error. (`archive verify` already says *not checked: MAINTAINER key \<id\> is not carried by this archive*; it has no `remotes/` side to classify.)

## `doctor`

**`doctor --format json`: `doctor-report-v1`, plain `doctor` only.** The fields (`verify`, a whole `verify-report-v1`; `issues[]` with the typed `repair`; `summary`), the closed sets and the repairs a machine may run are in [JSON output](../json.md#doctor-report-v1). The output of `doctor --repair-…` and of a recovery mode stays text, and `--format json` with one is a usage error (exit `2`, nothing on stdout). The exit code is the text's.

**`doctor --repair-tails [--plan-only]` truncates the incomplete final bytes of every file listed here**, saving them first, and refuses interior damage in any of them, the same way with or without `--plan-only`. The list is what `prikk doctor --repair-tails --plan-only` prints, one line for each file, in this order, named as the program names them: `WAL`, `pointer index`, `trust keys`, `trust policy`, `author keys`, `received index`, `pointer index generation log`, `received index generation log`, `trust policy generation log`, `ref log`, `trust chain`, `trust witness`, `trust anchor`, `unaccepted log` (a line reads `nothing to repair` where the file has no incomplete final bytes).

**`doctor --remove-ref-candidates` removes the files left in `.prikk/refs/tmp`, saving each in the recovery log first.** They are ref pointer
candidates from the publication path RFC 102 Stage 4 retired; no version writes one and no code reads one. It refuses at a running publisher of a
ref a candidate names (it never waits), and at a non-file in the directory. `--plan-only` prints each file, what it is and its size, and writes
nothing; a repeat prints `no ref pointer candidate remains`. It also removes an empty directory in `refs/tmp` (nothing is saved for it); a directory
that holds something, a symbolic link or anything else makes it refuse, naming the entry: prikk never wrote it, so no prikk command removes it. It runs alone. `prikk doctor --recovery-restore <run>` recreates a removed file where
nothing is.

**`doctor --remove-stale-temps` removes the temporary files an atomic replace left behind.** `commit`, `seal`, **`verify`** (it writes the replay-verified record with no writer lock), `init`, `format upgrade` and `doctor --rebuild-caches` write a file whole beside its destination (`<file>.tmp.<pid>.<writer token>.<random>`, in `.prikk/`, `.prikk/cache/` and `.prikk/containers/`) and rename it over the destination; a command killed in between leaves the copy. **The destination holds the real bytes, so removing a temporary loses nothing and the verb saves nothing** (it writes no recovery-log entry). **The rule:** a temporary is removed only when its **name proves it was made on this machine** (the token is a hash of the machine identity and pid namespace the lock judge reads, never the identity itself) **and the pid in it is not running**; the judgement is made again, under the lock, just before each removal, and **a pid that is running, a reused one included, keeps the file.** `verify` prints one `warning:` line per such file (nothing at zero) and `temp_files.stale` in JSON; `--plan-only` lists what would be removed. **A temporary whose writer cannot be judged** (a name with no writer token, as an older prikk wrote it ([what older releases left](../release-compatibility.md#what-older-releases-left)), another machine's, another pid namespace's) is listed as such (`temp_files.unjudgeable`, with its reason) and removed only with **`--force`**, which is a person's decision, as for `unlock`. **The worktree's own leftovers (0.71.0).** A worktree write that is stopped (`bundle import --adopt`, `archive import --adopt`, `branch switch`, a checkout) leaves `<file>.tmp.<pid>.<writer token>.<random>` beside the file it was to replace; 0.63.0 through 0.70.0 named it without the token (`<file>.tmp.<pid>.<random>`), so a leftover of those releases cannot be judged. The verb lists the ones beside **a file the current branch tracks or the recorded baseline names** (a name the repository itself tracks is a file, not a leftover; one beside a file nothing tracks is not listed: **a stopped `branch switch` whose target branch adds a file that neither the current branch nor the baseline names leaves its temporary beside a file nothing tracks yet, which the verb does not list; `worktree-status` and `commit` still name and refuse it, and you delete it**), by the file's path in the worktree, and **removes one only when its name proves it was made on this machine by a pid that is not running**. **A worktree temporary whose writer cannot be judged is listed (`kept`, with the reason) and never removed, `--force` included:** the worktree's files are yours, so you delete it. Nothing is saved when one is removed: it is a copy of bytes the repository holds. `worktree-status` names an untracked file of that shape (its line says the file is a temporary a stopped write left, and which file it was writing) with the `[refused: …]` that `commit` raises for it. `--remove-stale-temps` without `--force` is on the machine-repair list (`is_machine_repair`); with `--force` it is not. It refuses at a running holder of the active lock (it never waits) and runs alone (only `--plan-only` and `--force` go with it). **No prikk command deletes key material:** a `setup` or `key generate` that stopped may leave `<seed>.tmp.<pid>.<nanos>` beside a key, which `key status` lists as the user's to remove (`temporary file: <path> (…)`; `roles[].temporary_files` in JSON). The retired `object temp warnings: N` line of `verify` (a class nothing has written since format 3) and `PRIKK-DOCTOR-OBJECT-TEMP-DEBRIS` are gone; `warning_counts.object_temp_files` stays in `verify-report-v1` at `0`.

**`doctor --rebuild-caches` rebuilds every derived cache that has a divergence check, and removes a damaged
trusted-history cache.** The two it rebuilds are `.prikk/cache/commit-index.v2` and
`.prikk/cache/lifecycle-state.v1`; both only save `commit` work and hold no history, so the verb writes no
recovery-log entry. It names each cache and the count it read:
- **the commit-index** is rebuilt from the worktree: every file `commit` would scan is read once (the
  current branch's baseline decides each file's kind) and a correct index is written. A file written too
  recently to trust (see below), changed while being read, or holding content `commit` refuses is read but
  left out;
- **the lifecycle-state cache** is rebuilt by **a full replay of the current branch's lineage from scratch**
  — never an incremental step, never the old cache — and written with its step count reset. It prints how
  many blocks it replayed and how many nodes it wrote. A branch with no published history has nothing to
  cache; the verb says so and leaves the file alone;
- **the trusted-history cache** (`.prikk/cache/trusted-history.v1`) is removed when `doctor` would
  note it damaged, and the verb says so (`trusted-history cache: damaged; removed: …`; `--plan-only` says
  `would be removed`). The next write judges the history once and keeps it again. It is not rebuilt here: the
  judgement belongs to a write. **Something at that path prikk did not write** (a directory, a symbolic link)
  refuses the verb, plan and run alike, before anything is written, and is never removed. **Nor is an entry prikk could not inspect**
  (its kind, or the file, could not be read: permissions): the verb refuses it in words, *… could not be inspected (…), and prikk does not
  remove what it cannot tell is its own: …; nothing was removed or written*.

Both run under one lock, the active lock `commit` takes: a `commit` running meanwhile fails with `lock
conflict` instead of racing it. `--plan-only` takes no lock, counts what it would read (files; blocks) and
writes nothing. It runs alone (only `--plan-only` goes with it). `verify` and `doctor` name it when they
find either divergence (a commit-index entry `commit` would trust fails both; one it reads again is a warning in both); for the lifecycle cache they say **before your next commit**, because `commit`
trusts that cache for an incremental step (a full replay replaces it only every 64 steps), so a divergent one
can make the next commits wrong. `doctor`'s severity stays a warning, so no repair is blocked.

**`doctor --unaccept-all [--plan-only]` (0.72.0, format 12) is the way out of a log of work taken back that is missing or damaged inside** (a log that is **missing** at format 12 is damage, never *nothing was taken back*). Every command that must know what was taken back (`sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept`, `archive export`) refuses over it, naming this command; `verify` runs every other stage, names the log and exits `1`; `show` goes on and says it is not known whether an accepted patch is still accepted; `commit`, `seal`, `log` and `bundle` do not read the log. `--plan-only` lists the claims and patches and writes nothing. The run **sets the damaged file aside (kept, and named)** and writes a new log in one replacement that takes back **every** held claim that names a patch no block holds (one such patch is enough), and says what that costs: *accepted work that you still wanted is no longer pending either. Accept an artifact that carries it again to have it back.* Over a log that is sound it refuses and names `prikk sync unaccept`; **over an incomplete record at the end of the log it refuses and names `prikk doctor --repair-tails`** (the way out of that state: it removes the incomplete bytes, saving them first, and loses nothing that was taken back); below format 12 there is no log and it says so. `--format json` is not taken.

## `unlock`

**`unlock --format json`: `unlock-listing-v1`, the listing only.** The fields, the closed sets and the rule for `path` are in [JSON output](../json.md#unlock-listing-v1). **Liveness is advisory, as the text says:** `does-not-appear-running` and `unknown` are not proof it is safe to clear a lock. `--lock`, `--yes` and `--force` with `--format json` are a usage error (exit `2`).

## `compact`

See [Durability](../durability-recovery.md) and [Concurrency and Locking](../concurrency-locking.md).

## `format`

**`format upgrade` is explicit, verified and one-way.** Format 7 is format 6 plus "an object id may hold several records, the last
authoritative", format 8 adds "a repository path may be non-ASCII", format 9 "a trust change is a record in the trust chain" (see
`trust maintainer add`), and format 10 "the chain has an anchor, a second witness outside `trust/`". A repository may
be any of 6 to 12 ([which release made which](../release-compatibility.md#repository-format-transitions)). **New repositories are format 10,
unless `prikk init --repository-format 8` or `9` asks for an earlier format.**
`prikk format upgrade` moves a format-6, 7, 8 or 9 repository to 10 in one step. It takes the writer lock, runs the same verification as
`prikk verify` and refuses — changing nothing — unless it would exit 0. **It then derives the trust set first, so a broken chain or witness is refused and no anchor is ever made from one; completes the witness if a killed trust writer left the chain one record ahead (and makes it, empty, where there is none: formats 6, 7 and 8 have none, and a format-9 repository has none until its first trust change); writes the anchor, `.prikk/anchor/trust.container`, whole from the witness's records through a temporary file and a rename, replacing any anchor file already there; and only then overwrites the `.prikk/FORMAT` marker in place and flushes it** (no rename; the marker is one digit and a newline before the upgrade and `10` and a newline after it, so it is one three-byte write at offset 0). A kill before the anchor's rename leaves the repository as it was; after it and before the marker, a format-9 repository that holds an anchor file, and the run again completes it. Nothing else stored is rewritten. **It writes the anchor, the witness where there is none, the marker, and the `verify` it runs first writes the replay-verified record, `.prikk/cache/replay-verified-blocks.v1` (a cache, which `verify` rebuilds and which carries the version); nothing else: no chain record and not even the chain's container** (the first trust change after it creates it). It is idempotent on a format-10
repository, never runs by itself, and has no inverse: an older prikk that does not know format 10 refuses the
repository at open (`unsupported format version: 10`; [which](../release-compatibility.md#repository-format-transitions)). **`prikk format upgrade --to 11` (0.69.0) moves a repository of 6, 7, 8, 9 or 10 to format 11, on demand:** a plain `format upgrade` stops at 10, and nothing else moves a repository to 11 but `--to 11` (`init` and `setup` make 10, and keep an 11 they find). **Format 11 is format 10 plus one trust record kind, tag 5, which moves a retired key's point earlier** (`retire --key-id K --at …` of a key that is retired already; see below): a record that is not there changes nothing, so every repository stays readable by the same reader until the first move is written; but the marker says 11, and **a prikk older than 0.69.0 refuses the repository at open with `unsupported format version: 11`** (it is not damaged: upgrade prikk). It is one more three-byte write of the marker and has no inverse. **Over a lost or damaged marker, `--to 11` restores the marker and goes on to 11 in the same run** (the restore is the one above; it prints both); a plain `format upgrade` stops at the restore. **It runs the same verification as the upgrade to 10, except that it does not wait for findings of *what keys signed*** (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`, `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` and `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`, the publication-trust findings): a key retired at a point it signed after leaves `verify` at 1, and the move that contains the theft further needs this upgrade, so it must not be refused for that finding. Its line then says *upgraded from N to 11; `prikk verify` still reports findings of what keys signed: the move you need is now possible*, so an exit `0` does not read as all well. **Every other blocking condition keeps refusing it**, nothing written: the chain's own findings (a record that does not link or verify, a record kind this prikk does not know, an invalid policy), a lost or damaged marker (the restore's verification is the strict one), an anchor that disagrees with the chain, an interrupted ref publication, and any failure in objects, refs, the WAL or a stage. A plain `format upgrade` (to 10) waits for every finding, as before. For non-ASCII paths, `commit` and `worktree-status` suggest it in one situation only: a non-ASCII path in a
format-6 or format-7 repository is refused, naming the path, the format needed and `prikk format upgrade`.

**`prikk format upgrade --to 12` moves a repository of any format from 6 to 11 to format 12, on demand** (`init` and `setup` make 10; a plain `format upgrade` stops at 10, and nothing else moves a repository to 12). **Format 12 is format 11 plus two things: the record that retires an AUTHOR key** (`prikk trust author retire`, below), **and the log of work taken back** (`.prikk/unaccepted.container`, made empty before the marker moves; `prikk sync unaccept`, below). A record or a file that is not there changes nothing, but the marker says 12, and **every prikk older than 0.72.0 refuses the repository at open with `unsupported format version: 12`** (it is not damaged: upgrade prikk; there is no way back: the two commands that need format 12 say so when they refuse, the help line says so, and the upgrade says so when it is done). It runs `verify`'s check first, as the other upgrades do. **When it is done it names what it wrote**: the marker, the empty log (`.prikk/unaccepted.container`, **only where this run made it**: the empty file of an upgrade that stopped is not named), the replay-verified cache, and from a format below 10 the chain's anchor and witness (the witness only where there is none); and what format 12 brings, `prikk trust author retire --key-id <id>` and `prikk sync unaccept <patch-id>...`. **Over a lost marker**, `format upgrade` restores 12 where the log of work taken back is there or the chain holds a retirement of an AUTHOR key, and says so; an upgrade that stopped between the log and the marker left a working format-10 (or 11) repository with an empty log in it, which every command and every older prikk reads as before (run, with published 0.71.0), and `format upgrade --to 12` finishes it. A prikk older than 0.72.0 also cannot read **a trust record that holds a retirement**: `prikk trust import <file>` of one says `not a trust-record file: a chain record is not exactly one sound frame` and writes nothing (run, with 0.65.0 to 0.71.0).

**`prikk format show [path] [--format json]`** prints the repository's format and **writes nothing**: it opens the repository as every reader does and reads the marker, with no `verify` and no lock, so it is cheap enough to run before every delivery. Text: `repository format: 8`. JSON: `format-show-v1`, `{"schema_version": "format-show-v1", "format": <the repository's>, "current": <the default format, 10>}`. **`current` is the default format, the one `init` makes (10), and not the newest format this prikk reads (12)**: a `format` of 11 or 12 above it is a repository this prikk reads. It refuses what every reader refuses, with the same ids: a lost or damaged marker (naming `prikk format upgrade`), a number this prikk does not read, no repository.

See [Release Compatibility](../release-compatibility.md).

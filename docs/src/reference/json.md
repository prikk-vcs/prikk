# JSON

Every command that takes `--format json` prints **one JSON document** on stdout. This page is the contract for those documents: for each
schema, every field's type, its **presence class**, the values of an enum-like field and whether the set is closed or open, and the release
that added it. It is written from the design in RFC 174 and **kept true by a test** (`j1d_conformance`, run with the suite **on Linux and macOS**; the emitters are the same code on every system, and the test checks shapes): the
test runs every form on real repositories and fails when a document carries a path this page does not list, when a field this page calls
always-present is missing, when a closed set is missing a value, or when a number or a nesting is past its bound.

**Not every promise is on every row.** A row marked `[code]` in its notes is read from the code that writes it and is **not exercised by a
fixture of this test**: the test requires such a row *not* to be emitted by its corpus, so the day a fixture emits it the flag must come off. A `[code]` row whose note says *held by* a test is exercised by that other test.

## What a consumer may rely on

- **Presence classes.**
  - **P** — always present, never `null`.
  - **N** — always present, and may be `null`. The note says when.
  - **A** — absent by a stated rule, never `null` when present, unless its row says so. The rule is in the notes, in words. A field never moves between N and A.
- **A closed set** lists every value the field can have (`closed: …` in its row). **A value is added to a closed set only after the consumers are
  told, and in the release whose `### Output changes` names it.** The closed sets are the ones a consumer decides on, **and this is the whole list**
  (a test compares it with the rows; every `schema_version` is closed too). **A set not listed here is open.**

<!-- closed-sets -->
- `bundle-preview-v1`: `conflict`
- `bundle-preview-v1`: `connectivity`
- `bundle-preview-v1`: `effects[].kind`
- `bundle-preview-v1`: `sealed_by_signatures[].outcome`
- `doctor-report-v1`: `issues[].repair.action`
- `doctor-report-v1`: `issues[].severity`
- `extract-report-v1`: `point_kind`
- `merge-plan-v1`: `action`
- `merge-plan-v1`: `items[].outcome`
- `merge-plan-v1`: `items[].side`
- `merge-plan-v1`: `outcome`
- `merge-plan-v1`: `status`
- `patch-plan-content-v1`: `content[].content.kind`
- `path-content-v1`: `kind`
- `show-report-v1`: `patches[].operations[].content.content.kind`
- `show-report-v1`: `patches[].operations[].content.kind`
- `show-report-v1`: `patches[].operations[].content.new.kind`
- `show-report-v1`: `patches[].operations[].content.old.kind`
- `show-report-v1`: `patches[].operations[].content.preimage.content.kind`
- `show-report-v1`: `patches[].operations[].content.preimage.kind`
- `status-report-v1`: `queue.target_ref_status`
- `status-report-v1`: `queue.threshold_status`
- `trust-apply-v1`: `action`
- `trust-import-v1`: `keys[].state`
- `trust-list-v1`: `chain[].action`
- `unlock-listing-v1`: `locks[].kind`
- `unlock-listing-v1`: `locks[].liveness`
- `unlock-listing-v1`: `locks[].liveness_reason`
- `verify-report-v1`: `closed_branch_set_aside[].object_type`
- `verify-report-v1`: `received_unadopted[].object_type`
- `verify-report-v1`: `stages[].status`
- `verify-report-v1`: `temp_files.unjudgeable[].reason`
- `verify-report-v1`: `ways_out[].repair.action`
- `worktree-status-report-v1`: `changes[].authoring`
- `worktree-status-report-v1`: `changes[].kind`
<!-- /closed-sets -->

- **An open set** (`open`, with the values known today) may gain a value in any release, named in that release's `### Output changes`. A
  reader that meets one it does not know carries it as a string. `log`'s `blocks[].kind` is open and its spellings are shipped: `Root`,
  `Normal`, `Merge`.
- **`-v1` changes only additively:** a new field is always written (so P or N), a new value of an open set, a new value of a closed set after
  notice. A successor schema would be announced with at least two minor releases of overlap; none is proposed.
- **Numbers** are unsigned integers, at most 2^53 − 1. **Nesting** is at most 12 levels. Both are promised by argument and checked on every
  document the test produces.
- **Shipped spellings stay as they are:** `Normal`/`Root`, `not_evaluated`, the `prepo-` schema names, `import_refusals[].id`, **and `unlock-listing-v1`'s `locks[].kind` values with a colon** (`container:ref-pointer-index`, `container:ref-log`, `container:received-index`, `container:trust-policy`, `container:object-store`): they are the spellings `unlock`'s text already prints and inklkunn reads today, kept so the JSON and the text name a lock alike. **New names:**
  schema `<thing>-v<N>`, fields `snake_case`, values and ids lower-case kebab.
- **Not promised:** the wording of any `message`, `detail`, `note` or `reason` that is prose; hunk text; key order and whitespace; array order
  except where a row says one; and any text (non-JSON) output.
- **`since`** is the release a field came in:
  - **for a released field,** the first release whose code that writes the schema holds the field's name, **never earlier than the row that
    holds it**; a field that shows its schema's own release was part of the schema when it shipped;
  - **for a field not yet released,** the release it ships in;
  - **it can read early** where the same name was written earlier for something else.
  The test checks that every `since` is a release no later than the next one, and that no row is earlier than its parent row.
- **Where a path is not listed, it is not emitted.** An object whose keys depend on data is listed key by key (`objects.<type>` below).

## The AUTHOR key a patch names

`show`, `status` and `sync pending` give each patch an `author` object (`outcome`, `key_id`, `public_key`), and `sync accept` gives each carried patch an `author_signatures[].signature` object of the same three fields, **since 0.70.0 with `public_key`: the key recorded for the id, as 64 hex digits, to compare with `prikk key public --role author` on the author's machine** (and `prikk trust author list` shows every recorded key). **A recorded key is continuity, never a trust decision**: the first sighting of an id binds it, and checks it against nothing. Each `(outcome, public_key)` pair has one meaning:

| `outcome` | `public_key` | meaning |
|---|---|---|
| `sound` | the key | the signature verifies against the key recorded for the id |
| `unverifiable` | `null` | nothing is recorded for the id (says nothing against the patch) |
| `invalid` | the key | one key is recorded for the id, and the signature does not verify against it: compare this key |
| `invalid` | `null` | two different keys are recorded for the id (a legacy state): compare each, with `prikk trust author list` |
| `retired` | the key | **0.72.0, format 12 only:** the signature verifies against the key recorded for the id (what `sound` says), and this repository retired the AUTHOR key (`prikk trust author retire`) **by its id or by the key it verifies against** (the same seed under another id is retired too) when the patch was on no local branch; shown beside the work, refusing nothing (`prikk verify` prints nothing for it) |
| `unreadable` | `null` | the recorded keys cannot be read, so the signature was not checked: restore this repository's `.prikk/` from a backup taken before the damage, or, in a new repository that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`), run `prikk archive import <archive> --adopt` on an earlier archive (`prikk verify` fails over the same damage) |

`sync accept` refuses a signature that does not verify and a damaged store, so its `author_signatures` hold only the `sound`, `unverifiable` and (format 12 only) `retired` rows: what it accepts is on no branch here, so a key this repository retired reads `retired` there too. With several AUTHOR signatures on one patch, the object is about the one that failed, and where none failed, the first without a recorded key, else the first.

## Exit codes

The whole promise, and nothing else is promised:

- **0:** the command ran, and the document is the answer. That includes `bundle preview` with `import_refusals[]` (the refusals an import
  *would* raise are part of the preview, not a failure of it), `checkout --patch-plan` with `not_found[]`, and an empty `tree --prefix` or
  `diff --path`: a filter that matches nothing is an empty answer, not a refusal.
- **1:** a refusal (a `refusal-v1` document), or a report whose verdict is "no" (`verify` not ok, `worktree-status` with changes, `trust
  maintainer check` of an id that is not adopted, `archive verify` that is not consistent). The schema's own name says which.
- **2:** a usage error, with **nothing on stdout**. **A malformed point or path is exit 2 in every reader** (`log`, `worktree-status`, `diff`,
  `tree`, `cat`, `extract`, `checkout`, `show`), with the same sentence. A well-formed point that names nothing this command can read at is
  exit 1, `point-not-found`.
- **No other code from `prikk`.** A process ended by a signal, or by a wrapper's timeout, is outside the promise.
- **Exactly one document on stdout** in every case: a report that exits 1 is never followed by a `refusal-v1`. `--format json` on a command
  that has no JSON form is exit 2.
- **Any command with a JSON form can refuse instead of printing its own document: that is a `refusal-v1` and exit 1.** The **Exit codes**
  line under each schema gives the exit codes of the schema's own document, and names a refusal only where it says more than this.

## Refusals: `refusal-v1`

**Under `--format json`,** every refusal of a command with a JSON form prints `refusal-v1` on stdout and exits 1; the prose stays on stderr beside it. Without `--format json` nothing is printed on stdout for a refusal. **`message` is
that prose** (without `error: `) and is not promised. An id is decided from the error's kind, never from its words.

**The ids.** `refusal` is **open**: an id may be added in any release, named in its `### Output changes`; a consumer that does not know one
treats it as an ordinary refusal.

| id | meaning |
|---|---|
| `not-a-repository` | the directory holds no `.prikk` |
| `point-not-found` | this point names no block this command can read at: an absent ref, a block id the repository does not hold, a block id of another kind (`object <id> is a patch, not a block`), or a block id where the command needs a branch (`log`, `worktree-status`); also `cat` of a path on a branch that has no published history yet (`tree` and `log` answer such a branch with an empty listing, exit 0). The message says which |
| `object-not-found` | `show` of an id the store does not hold |
| `not-an-ancestor` | `log --after <block>`: the repository holds the block and the ref's own listing does not contain it: a block of another branch, one that is in the history only as a merge's parent, or a block in the history of a tag given as `--ref` (a tag names one block and has no range of entries after another). For the first two the message names `prikk log --ref <ref> --paths`, which builds an index from the root; for a tag it names `prikk log --ref <branch> --after <block>` |
| `path-not-found` | `cat`: the point resolves and the path is not a file there |
| `lock-conflict` | another command holds a lock, or is publishing: wait and run the command again. **`archive export` and `archive import` print it since 0.64.0**; 0.60.0 through 0.63.0 printed `refused` for them over a held lock |
| `interrupted-publication` | a publication stopped before it finished; the message names `prikk ref complete` or `prikk unlock` |
| `branch-closed` | a writer onto a closed branch (`seal`, `merge --into`, `sync seal`, `commit`, `rollback-draft --append-inverse`, `branch create` over the name): the message names `prikk branch reopen <ref>`. **Typed since 0.65.0, not yet printed:** none of those commands has a `--format json` form, so no document carries this id today; it is the id a JSON form of any of them will print, and the reason a consumer should not read the words |
| `history-not-trusted` | 0.66.0: a command that would build on history the repository does not trust (`seal`, `sync seal`, `merge`, `branch create`, `tag create`, `sync adopt-tag`, `branch reopen`): the message gives the first finding (`PRIKK-TRUST-…`) and the ways out. As with `branch-closed`, **typed and not yet printed:** none of those commands has a `--format json` form. An adopting import does not refuse with it: it keeps the branch under `remotes/` and its report carries the reason |
| `damaged-repository` | a missing or damaged object; a `.prikk/FORMAT` marker that is lost or is not a number (0.71.0: `cat` and `extract` say this too, where they said `not-a-repository`) |
| `unsupported-repository-format` | 0.71.0: the repository's `.prikk/FORMAT` marker holds a number this prikk does not read (the message says the repository may have been written by a newer prikk, and to upgrade prikk before restoring or changing anything); not damage (a marker that is not a number stays `damaged-repository`). Every command with a JSON form that opens the repository prints it: 0.70.0 and earlier printed `refused` for all of them, and `cat` and `extract` printed `not-a-repository`. `init` over such a repository is `damaged-repository` as before |
| `concurrent-init` | `init` (0.60.0): another `prikk init` was creating the repository at the same moment, so this one met a name the other had just made or an entry the other had just renamed; the message says to run `prikk init` again, which finishes the repository |
| `io-failure` | a real I/O or resource failure |
| `input-not-found` | the named bundle or archive file is not there |
| `input-undecodable` | the file is there and is not a valid artifact |
| `destination-exists`, `destination-inside-repository`, `temporary-sibling-exists` | where `extract`, `cat --output` or `archive export` would write |
| `over-max-bytes`, `over-max-files` | a `--max-bytes` or `--max-files` bound |
| `claim-not-found`, `not-a-claim`, `claim-has-several-parents`, `claim-parent-not-sealed`, `claim-signature-invalid`, `claim-does-not-fold`, `claim-chain-shared-block`, `claim-chain-cycle` | `extract --claim` |
| `case-collision`, `no-checkpoint-in-reach` (with `reason`), `outside-version-rule` | `extract` and `cat`; `outside-version-rule` also `bundle import`, `bundle preview`, `bundle verify` and `archive import` |
| `rollback`, `diverged`, `does-not-connect`, `forged-publication-signature`, `repository-format-too-old` | `bundle import`, `archive import`; `repository-format-too-old` also `bundle preview` |
| `signature-created-at-not-zero` | **retired (0.68.0): never printed.** It was printed by 0.67.0 alone (`bundle import`, `bundle preview`, `bundle verify`, `archive import`, `archive verify` and `sync accept`) for a received signature whose `created_at` was not 0, a field the signature does not sign; 0.68.0 writes 0 there and refuses nothing. The id stays here so a script written for 0.67.0 can read its meaning |
| `repository-format-mismatch` | `init --repository-format N` (0.62.0) over an existing repository of another format: the message names the repository's format and the way on, if there is one. `prikk format upgrade` moves a repository of format 6, 7, 8 or 9 to format 10 (`--to 11` or `--to 12` moves one to that format), and no command moves a repository to an older format. **Nothing is written**. Over a repository of format 11 or 12 every N is refused, and over one of format 10 every N but 10 |
| `maintainer-key-id-adopted-with-different-key`, `maintainer-key-id-bound-to-removed-key` | `trust maintainer add` |
| `maintainer-key-bound-to-another-id` | 0.68.0: `trust maintainer add` and `trust apply` (and `rotate`, which has no JSON form): the public key is bound to another key id already, adopted, retired or removed now. The message names that id and the way out for its state (the key signs as that id; a new key made by `prikk key generate --out <path> --role maintainer`, or on Windows `prikk key generate`; add the key back as that id). **Nothing is written.** The two ids above say the opposite: an id held by a different key |
| `maintainer-key-id-malformed`, `maintainer-public-key-malformed` | 0.67.0: `trust maintainer add` (`--key-id`, `--public-key`) and `trust maintainer rotate` (`--to`, `--public-key`): an argument that is not a key id (letters, digits, `-` and `_`, at most 128 bytes, not a Windows device name) or not a public key (64 lowercase hex characters); the message names the argument. Before 0.67.0 `add` printed `refused`; `rotate` has no JSON form |
| `delivered-history-fails-verify` | 0.70.0: `bundle import --adopt` of an advance (`bundle preview --adopt` lists it in `import_refusals[].id`, and its `conflict` is then `undetermined`, not `applies-cleanly`): an object the delivery brings, through any parent of the new tip and not reachable from the branch's own tip, would fail `prikk verify`: a state root that does not replay, a checkpoint that does not describe its Block, a merge baseline that is not a common ancestor, a Patch author signature that does not verify; the message names the object and `verify`'s reason and says the sender runs `prikk verify`; nothing was written. **0.71.0: a first adoption (`bundle import --adopt` of a branch new here), `archive import --adopt` of a ref new here, and `merge` of a received branch refuse the same way, before the first write, and the message names the way that still reads the files (the same import without `--adopt`, then `prikk extract --ref remotes/<ref>` or `prikk cat`)**; a plain import does not refuse |
| `worktree-files-in-the-way` | 0.67.0: `bundle import --adopt` and `archive import --adopt` (`branch create`, `merge --into` and `sync seal` refuse in the same words and have no JSON form): files the current branch does not track are where the write would put its files; the message names them, and what was written (most often nothing). Before 0.67.0 the two imports printed `refused` |
| `author-key-conflict` | 0.71.0: `bundle import`, `archive import` (and `bundle preview`'s `import_refusals[].id`): the delivery carries an AUTHOR key id this repository has recorded with another public key (one id binds to one key); nothing was written. A verdict on the delivery only: a failure to read this repository's own author keys is `refused`. 0.70.0 printed `damaged-repository` or `refused` |
| `admission-refused` | 0.71.0: `bundle import`, `archive import` (and the preview): an object the delivery carries is not admitted: the signature-count bound, or an AUTHOR signature that does not verify; nothing was written. A verdict on the delivery only: a failure to read this repository's own objects or keys (a damaged container) is `refused`, in the preview as in the imports. 0.70.0 printed `refused` |
| `store-refused` | 0.71.0: `bundle import` (and the preview): the store would not write a carried object (the same id under a different envelope, an envelope the repository format rejects); nothing was written |
| `adoption-refused` | 0.71.0: `bundle import --adopt` (and the preview): a hard refusal of the adoption that has no id of its own (a queue that owns the branch name, the receiver's maintainer key not adopted); a file in the way of the tip is `worktree-files-in-the-way`; nothing was written. 0.70.0 printed `refused` |
| `archive-not-consistent` | 0.71.0: `archive import`: the archive is not what `archive verify` accepts (a signature that does not resolve, a damaged record); stage 0 finds it before any object is written. 0.70.0 printed `refused` |
| `merge-base-ambiguous` | 0.68.0: `merge-plan` (`merge` and `merge-evidence` refuse in the same words and have no JSON form) without `--baseline-block`: the two sides share more than one newest block (two merges of the same lines, each way). **0.69.0 narrows the meaning, not the id:** several newest common blocks **and the merge is proven from none of them** (each is tried in block id order; a criss-cross that is proven from one is merged and named). The message says that with the count tried, names **no block**, and names the way on today (`prikk diff --from <left> --to <right>`, `prikk extract --ref <right> <new directory>`); with one newest block a failing proof keeps its own id. Before 0.69.0 it was refused whenever there were several, naming each. **Nothing is written.** Two sides that share no block are a precondition (`refused`), as a given baseline that is no ancestor of a side always was |
| `maintainer-key-id-not-the-keys`, `maintainer-public-key-unusable` | `trust maintainer add` (0.61.0): a key id of the shape `ed25519-` and 16 hex digits that is not the key's own (the message names the id to type), and a public key that can verify nothing (not a point, or small order) |
| `author-key-retired` | 0.72.0: `commit` and `rollback-draft` (no JSON form; the id is the refusal's own): the AUTHOR key they would sign with was retired in this repository (`prikk trust author retire`, format 12); nothing was written, and the sentence prints the key's two files by path and the command that makes a new key |
| `unaccept-incomplete`, `unaccept-sealed`, `unaccept-not-accepted` | 0.72.0: `sync unaccept` (format 12): **exactly the patches named, or nothing**, and nothing was written. `unaccept-incomplete`: the ids are not all the patches that go with them (the rest of a claim that holds one, of another claim that holds a patch of those, or of a pending claim that builds on them); the message prints the whole command that works, and `details` carries it. `unaccept-sealed`: a patch given is named by a sealed block (the message names the branches, and `prikk rollback-draft`). `unaccept-not-accepted`: an id given is no accepted, unsealed patch here (the message names `prikk sync pending`) |
| `chain-needs-upgrade`, `statement-signer-not-adopted`, `statement-signature-invalid`, `statement-trust-tip-mismatch`, `block-not-in-history`, `statement-action-invalid` | `trust apply` (0.61.0): the repository is not format 9 or later (or, for a `move-earlier` statement, not format 11, since 0.69.0; **and `trust import` of a record that retires an AUTHOR key, 0.72.0: the repository is not format 12, and the sentence names `prikk format upgrade --to 12`**); the statement's signer is not adopted at this repository's trust tip (unknown, removed or retired); its signature does not verify; it was made for another trust tip; no local branch or tag holds the block it names (a block only `remotes/` holds does not count); or its action is not valid now (the verbs' own ids, such as `maintainer-key-id-not-the-keys`, are used where they apply). **Nothing is written before any of them**; a file that is not a statement is `input-undecodable` |
| `trust-record-exists`, `imported-chain-does-not-derive`, `no-trust-record` | `trust import` and `trust export` (0.61.0): the repository already has a trust record (a prefix of the file's included, unless an import of this very file started it: its journal says), or holds one that is not the file's; the file's chain does not derive (nothing was written); the source has no trust record to export. `trust import` also uses `chain-needs-upgrade` (a chain into a format-6, 7 or 8 stage, and, since 0.69.0, a chain that holds a `move-earlier` record into a repository below format 11) and `input-undecodable` (a file that is not a trust record) |
| `last-maintainer-key` | `trust apply` (0.61.0) of a statement that would remove or retire the last adopted key: a repository must not be left adopting nobody. (`trust maintainer remove` and `retire` have no JSON form: they print the same sentence as text, which was `integrity error: cannot remove the last trusted maintainer key …` for `remove` before 0.61.0 and is `precondition not met: …` now, with the same words, since it is no damage) |
| `refused` | the fallback for a refusal no raise site classified; see below |

### `details`, per id

`details` is always written. **An id that defines an object always prints an object; `null` is for the ids that define none.** Every value is
a value the command held when it refused.

| id | `details` | when |
|---|---|---|
| `claim-not-found`, `not-a-claim`, `claim-has-several-parents` | `{"claim_id"}`: the claim `--claim` named | always |
| `claim-parent-not-sealed` | `{"claim_id", "claim_parent_block_id"}`: the claim, and the parent block it declares that this repository does not hold | always |
| `claim-signature-invalid`, `claim-does-not-fold` | `{"claim_id"}`: the link that failed, not always the claim named | always |
| `claim-chain-shared-block` | `{"target_block_id", "candidates": [{"claim_id", "signature": {"outcome", "key_id"}}]}` | always |
| `unaccept-incomplete` | 0.72.0: `{"named": ["<patch id>"], "missing": [{"patch_id", "why", "claim_id"}], "command": "prikk sync unaccept <ids>"}`: what was given and counted (pending, or taken back already), each patch that is needed besides with its `why` (`same-claim`, `another-claim` or `builds-on`) and the claim that makes it needed, and **the whole command**, which works as printed | always |
| `unaccept-sealed` | 0.72.0: `{"patches": [{"patch_id", "branches": ["heads/main"]}]}`: each sealed patch given, and the local branches whose history holds it (empty where none does now) | always |
| `unaccept-not-accepted` | 0.72.0: `{"patch_ids": ["<id>"]}`: the ids given that are no accepted, unsealed patch here | always |
| `claim-chain-cycle` | `{"claim_ids": [...]}`: the loop in walk order, **the claim that closes it named twice** | always |
| `lock-conflict` | `{"holder_pid"}`: the pid the holder recorded in its lock. **For a person to read, never to decide on:** it can name another process in another pid namespace, or one that is gone | the object is always there; `holder_pid` only when the lock judge read a pid, **never with `PRIKK_LOCK_WAIT_SECONDS=0`**, which refuses without reading the lock |
| `interrupted-publication` | `{"ref_name"}` | the object is always there; `ref_name` only when the state names a ref (a damaged pointer index or a legacy timestamp gives `{}`) |
| `over-max-bytes` | `cat`: `{"size", "max_bytes"}` (`size` is a file's byte count, as in `tree` and `show`); `extract`: `{"total_bytes", "max_bytes"}` (`total_bytes` is the point's content, as in `extract-report-v1`) | always |
| every other id | `null` | |

### "The store did not change"

For each id below, a `refusal-v1` with exit 1 means **no ref moved, no block was sealed and no object became reachable**, and a test holds it
(`j1b_details_and_the_store`). **`refused`, `io-failure` and `damaged-repository` have no such row**: their cause is not known well enough to
claim it. **Every other id has no row either, because no test pins it for that id.**

<!-- store-unchanged -->
- `not-a-repository`
- `point-not-found`
- `object-not-found`
- `path-not-found`
- `input-not-found`
- `input-undecodable`
- `destination-exists`
- `lock-conflict`
- `interrupted-publication`
<!-- /store-unchanged -->

### Where `refused` can appear

`refused` is the fallback. **This list is generated from the conformance test's own cases, one line per case that prints it**; a case that
prints it is a refusal no raise site classified. What no case reaches is not on the list: **`bundle import`, `bundle preview`, `bundle verify` and `archive` import of an object over
the size bound**, and **`checkout --patch-plan` of a branch that has queued commits and no sealed block**, are known to print `refused` and no case builds them.

<!-- refused-list -->
- `log`: log --after, a received ref
- `log`: log --paths, a received ref
<!-- /refused-list -->

## Consumers' rows

- **`branch --all`'s `received[]`** has two fields, `ref_name` and `ref_state_id`. A received ref is never closed and never current; those
  two fields never existed on it.
- **`show`'s path** is `{path}` or, for a node that does not resolve, `{unresolved_node_id, reason}`: an A rule on its rows below.

## Commands with no JSON form

`merge-evidence` has no JSON form and stays text: `--format json` on it is exit 2. `doctor`'s `code` is an **open** set with no exception: every code is named
in the `### Output changes` of the release that adds it.

## The schemas

One section per schema, in alphabetical order. A heading is the schema name; the table under it is what the conformance test reads.

## `branch-list-v1`

**Command:** `prikk branch [list] [--all] --format json`. **Exit codes:** 0. **Since:** 0.39.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `branches` | array | P | 0.39.0 |  |
| `branches[]` | object | P | 0.39.0 |  |
| `branches[].closed` | boolean | P | 0.39.0 |  |
| `branches[].current` | boolean | P | 0.42.0 | `true` on the row of the branch `.prikk/current-branch` names, **open or closed** (0.66.0; `false` on a closed one before, beside `"closed": true`). A closed branch is listed only with `--all`, so without it no row is `true` there. It is *the branch you are on*, not a branch a command may extend: a writer given a closed one as `--ref` refuses (exit `1`) with the closed-branch sentence (`seal` with nothing queued says there is nothing to seal instead); `branch-closed` is that refusal's id, which no writer prints yet (none has a `--format json` form). No row is `true` where the pointer names a branch that does not exist or cannot be read |
| `branches[].ref_name` | string | P | 0.39.0 |  |
| `branches[].ref_state_id` | string | P | 0.39.0 |  |
| `received` | array | P | 0.39.0 |  |
| `received[]` | object | P | 0.39.0 |  |
| `received[].ref_name` | string | P | 0.39.0 | **`received[]` has these two fields only**: a received ref is never closed and never current |
| `received[].ref_state_id` | string | P | 0.39.0 |  |
| `schema_version` | string | P | 0.39.0 | closed: branch-list-v1 |
| `unpublished_current_branch` | string | N | 0.47.0 | the current branch when it has never been published, else `null` |

## `bundle-import-report-v1`

**Command:** `prikk bundle import --format json`. **Exit codes:** 0. **Since:** 0.56.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `adopted` | boolean | P | 0.57.0 |  |
| `class` | string | P | 0.56.0 | open: no-local-history, already-at-tip, rollback, fast-forward, diverged, does-not-connect |
| `dropped_signatures` | array | P | 0.56.0 |  |
| `dropped_signatures[]` | object | P | 0.56.0 | [code] {object_type, object_id, key_id, reason} |
| `dropped_signatures[].key_id` | string | P | 0.56.0 | [code] a signature not stored |
| `dropped_signatures[].object_id` | string | P | 0.56.0 | [code] a signature not stored |
| `dropped_signatures[].object_type` | string | P | 0.56.0 | [code] a signature not stored |
| `dropped_signatures[].reason` | string | P | 0.56.0 | [code] a signature not stored; **one value for a key not adopted and for a key this repository retired** (the text of 0.70.0 says *retired here* for the second) |
| `advanced_states` | integer | P | 0.70.0 | the states `--adopt` published: for an existing branch, the ones after its tip; `0` when nothing was adopted, **and `0` where the branch moved to a block that holds its own (0.71.0: the one state published is the receiver's own, not one of the sender's; `moved_to_block` is then set and `published_with` is `own-key`)** |
| `landed_as` | string | P | 0.57.0 | where the delivery landed; **since 0.70.0, with `adopted` false and `landed_as` the local ref (`heads/main`), the ref already held the bundle's tip, or a state that contains it, and nothing was written** (`remote_reason` says which) |
| `materialized_deleted_files` | integer | P | 0.57.0 |  |
| `materialized_into_worktree` | boolean | P | 0.57.0 |  |
| `materialized_unchanged_files` | integer | P | 0.57.0 | since 0.64.0 a file that already holds its bytes and its executable bit counts here whatever its other permission bits (0.63.0 counted a `0600` file as written) |
| `materialized_written_files` | integer | P | 0.57.0 |  |
| `merged_object_count` | integer | P | 0.56.0 |  |
| `object_count` | integer | P | 0.56.0 | since 0.70.0 not counting the ref-log records of a `single-ref-with-ref-log` bundle |
| `kept_received_pointer` | string | N | 0.70.0 | the RefState a received pointer holds that the adopted chain does **not** contain, which an adopting import leaves and names; `null` otherwise |
| `pointer_updated` | boolean | P | 0.56.0 |  |
| `recorded_author_key_count` | integer | P | 0.56.0 |  |
| `moved_to_block` | string | N | 0.71.0 | the Block an adopting import moved the branch to **when the delivered tip's Block holds the branch's own tip Block** (one new state, signed with this repository's own maintainer key, after the branch's last); `null` otherwise |
| `held_block` | string | N | 0.71.0 | with `moved_to_block`: the branch's own tip Block that it holds; `null` otherwise |
| `sender_ref_state` | string | N | 0.71.0 | with `moved_to_block`: the sender's tip RefState, which is stored and **not published here** (no `remotes/` pointer is written for it); `null` otherwise |
| `published_with` | string | N | 0.70.0 | open: carried-records, own-key; how an adopted branch was published (the sender's own records, unchanged, or the receiver's key); `null` when nothing was adopted |
| `removed_received_pointer` | string | N | 0.70.0 | the RefState a received pointer held, **removed** by an adopting import because the adopted chain contains it; `null` otherwise |
| `ref_log_record_count` | integer | P | 0.70.0 | the sender's signed ref-log records the bundle carried; **not** counted in `object_count`; **none is stored** by a plain import: a plain import keeps the history as received and moves no branch |
| `ref_name` | string | P | 0.56.0 |  |
| `ref_state_chain` | string | N | 0.56.0 | open: extends, older, unrelated; `null` when no pointer was compared |
| `ref_state_id` | string | P | 0.56.0 |  |
| `remote_reason` | string | N | 0.57.0 | why a delivery was not adopted; `null` otherwise. **Since 0.70.0, with `adopted` false and `landed_as` the local ref: the ref already held the bundle's tip (or a state containing it), so there was nothing to adopt and no pointer was written. When an earlier run was stopped before it wrote the files, the same import writes them (the `materialized_*` fields below); the text names it, the fields are the same** |
| `schema_version` | string | P | 0.56.0 | closed: bundle-import-report-v1 |
| `written_object_count` | integer | P | 0.56.0 |  |

## `bundle-preview-v1`

**Command:** `prikk bundle preview --format json`. **Exit codes:** 0 (refusals the import would raise are listed in `import_refusals[]`, still exit 0). **Since:** 0.37.0. What a `bundle import` of a delivery would do, written nothing.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `bundle_ref` | string | P | 0.37.0 |  |
| `class` | string | P | 0.56.0 | open: no-local-history, already-at-tip, rollback, fast-forward, diverged, does-not-connect; the delivery against `local_ref` (what `connectivity` says in fewer words) |
| `conflict` | string | N | 0.37.0 | closed: applies-cleanly, conflict, undetermined; `null` when `connectivity` is `does-not-connect` or `already-included`; `applies-cleanly` for `no-local-history` (all of it arrives, there is no local state to conflict with), and the answer for `fast-forward` and `diverged` |
| `conflict_detail` | string | N | 0.37.0 | the replay failure or the reason it cannot be told; `null` otherwise |
| `connectivity` | string | P | 0.37.0 | closed: no-local-history, does-not-connect, already-included, fast-forward, diverged |
| `effects` | array | P | 0.37.0 |  |
| `effects[]` | object | P | 0.37.0 |  |
| `effects[].after_bytes` | integer | N | 0.37.0 | `null` for a deleted path |
| `effects[].current_bytes` | integer | N | 0.37.0 | `null` for a created path |
| `effects[].kind` | string | P | 0.37.0 | closed: created, deleted, edited, permission-changed |
| `effects[].path` | string | P | 0.37.0 |  |
| `import_adoption` | object | N | 0.58.0 | `null` without `--adopt`, and `null` too where an `import_refusals[]` entry stops the adoption |
| `import_adoption.adopted` | boolean | P | 0.58.0 | [code] whether the delivery would land as a local branch |
| `import_adoption.advanced_states` | integer | P | 0.70.0 | [code] the states it would publish; `0` when it would not adopt, and `0` where the branch would move to a block that holds its own (`moved_to_block` is then set) |
| `import_adoption.landed_as` | string | P | 0.58.0 | [code] where it would land |
| `import_adoption.published_with` | string | N | 0.70.0 | [code] open: carried-records, own-key; `null` when it would not adopt |
| `import_adoption.moved_to_block` | string | N | 0.71.0 | [code] the Block the branch would move to because the delivered tip's Block holds its own (one state of its own); `null` when it would not move so |
| `import_adoption.held_block` | string | N | 0.71.0 | [code] with `moved_to_block`: the branch's own tip Block, which that Block holds; `null` otherwise |
| `import_adoption.sender_ref_state` | string | N | 0.71.0 | [code] with `moved_to_block`: the sender's tip RefState, stored and not published here; `null` otherwise |
| `import_adoption.reason` | string | N | 0.58.0 | [code] why it would not be adopted; `null` when it would |
| `import_class` | string | P | 0.56.0 | open: no-local-history, already-at-tip, rollback, fast-forward, diverged, does-not-connect; what `bundle import` of this delivery would classify as against the received pointer (`remotes/…`), not against `local_ref` (the text's `bundle import of this delivery would classify as:` line) |
| `import_ref_state_chain` | string | N | 0.56.0 | open: extends, older, unrelated; the delivery's ref state against the received pointer; `null` when no pointer was compared |
| `import_refusals` | array | P | 0.57.0 |  |
| `import_refusals[]` | object | P | 0.57.0 | [code] `import_refusals[].id` as it is shipped: the ids are `refusal-v1` ids and `author-key-conflict`, `adoption-refused`, `admission-refused`, `store-refused` (0.71.0: `bundle import --format json` prints each of them, and `worktree-files-in-the-way` where this listed `adoption-refused` for a file in the way of `--adopt`) |
| `import_refusals[].id` | string | P | 0.57.0 | [code] open |
| `import_refusals[].message` | string | P | 0.57.0 | [code] prose, not promised |
| `import_refusals[].object_id` | string | N | 0.57.0 | [code] `null` when the refusal is about no object |
| `import_refusals[].object_type` | string | N | 0.57.0 | [code] `null` when the refusal is about no object |
| `local_ref` | string | P | 0.37.0 |  |
| `manifest` | object | N | 0.37.0 | `null` when the bundle has no manifest |
| `manifest.repository_format` | integer | P | 0.37.0 | the format number the bundle declares: the repository's own for 6, 7 and 8, and **8 for a repository of format 9, 10, 11 or 12** (the trust chain and its anchor never travel) |
| `manifest.scope` | string | P | 0.70.0 | open: single-ref, single-ref-with-ref-log; the second means the bundle carries the sender's signed ref-log records (`bundle export --with-ref-log`), which prikk 0.69.0 and older refuse with `bundle manifest declares unknown scope tag 1` |
| `manifest.tool_version` | string | P | 0.37.0 |  |
| `ref_log_record_count` | integer | P | 0.70.0 | the sender's signed ref-log records the bundle carries, `0` unless its scope is `single-ref-with-ref-log`; not counted in `object_count` |
| `ref_state_count` | integer | P | 0.70.0 | the RefStates the bundle carries, so records for every state read apart from records for some (`bundle import --adopt` needs one per state) |
| `ref_state_chain` | string | N | 0.56.0 | open: extends, older, unrelated; the delivery's ref state against `local_ref`'s; `null` when no pointer was compared (for example `local_ref` holds no history) |
| `rename_note` | string | P | 0.37.0 |  |
| `schema_version` | string | P | 0.37.0 | closed: bundle-preview-v1 |
| `sealed_by` | array | P | 0.37.0 |  |
| `sealed_by[]` | string | P | 0.37.0 |  |
| `sealed_by_note` | string | P | 0.37.0 |  |
| `sealed_by_signatures` | array | P | 0.56.0 |  |
| `sealed_by_signatures[]` | object | P | 0.56.0 |  |
| `sealed_by_signatures[].key_id` | string | P | 0.56.0 |  |
| `sealed_by_signatures[].outcome` | string | P | 0.56.0 | closed: sound, unverifiable, invalid |

## `bundle-verify-v1`

**Command:** `prikk bundle verify --input <file> --format json` (needs no repository). **Exit codes:** 0 the bundle verifies; a bundle that does not is `refusal-v1`, exit 1 (`input-undecodable` for a file that is not a valid bundle). **Since:** 0.60.0. Whether a bundle file is internally sound, without a repository and without writing anything. **It verifies structure and internal consistency only, and never a signature:** a standalone bundle carries no trust material to check one against, so `verifies` is not `trusted`. To trust a bundle, import it and run `prikk verify`. `note` says so in prikk's own words (as the text's `note:` line does).

| path | type | presence | since | notes |
|---|---|---|---|---|
| `author_key_count` | integer | P | 0.60.0 | AUTHOR key entries in the bundle's author-key section: **recorded, never verified** (continuity only, not a trust decision) |
| `manifest` | object | N | 0.60.0 | `bundle-preview-v1`'s `manifest`: `null` for a bundle that predates the manifest section (the text says `manifest: not present`) |
| `manifest.repository_format` | integer | P | 0.60.0 | the format number the bundle declares, as in `bundle-preview-v1` (8 for a repository of format 9, 10, 11 or 12) |
| `manifest.scope` | string | P | 0.70.0 | open: single-ref, single-ref-with-ref-log; the second means the bundle carries the sender's signed ref-log records (`bundle export --with-ref-log`), which prikk 0.69.0 and older refuse with `bundle manifest declares unknown scope tag 1` |
| `manifest.tool_version` | string | P | 0.60.0 | the prikk that wrote it |
| `note` | string | P | 0.60.0 | **prose, not promised in its wording:** that this checks structure and internal consistency only, that no signature is cryptographically verified, and that a verified bundle is not yet a trusted one |
| `object_count` | integer | P | 0.60.0 | objects the bundle carries; since 0.70.0 **not** counting the ref-log records of a `single-ref-with-ref-log` bundle (`ref_log_record_count` beside it) |
| `ref_log_record_count` | integer | P | 0.70.0 | the sender's signed ref-log records the bundle carries, `0` unless its scope is `single-ref-with-ref-log`; not counted in `object_count` |
| `ref_state_count` | integer | P | 0.70.0 | the RefStates the bundle carries, so records for every state read apart from records for some (`bundle import --adopt` needs one per state) |
| `ref_name` | string | P | 0.60.0 | the exported ref's own name in the source repository |
| `ref_state_id` | string | P | 0.60.0 | the exported ref's RefState object |
| `schema_version` | string | P | 0.60.0 | closed: bundle-verify-v1 |
| `tip_block_id` | string | P | 0.60.0 | the ref's tip block |

## `diff-report-v1`

**Command:** `prikk diff --format json`. **Exit codes:** 0. **Since:** 0.46.0. The entries that differ between two points, or a point and the worktree.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `entries` | array | P | 0.46.0 |  |
| `entries[]` | object | P | 0.46.0 |  |
| `entries[].from` | object | A | 0.46.0 | A: absent exactly when `status` is `added` |
| `entries[].from.content_id` | string | A | 0.46.0 | [code] A: present exactly when `encoding` is `binary` |
| `entries[].from.encoding` | string | P | 0.46.0 | open: text, binary |
| `entries[].from.kind` | string | P | 0.46.0 | open: file |
| `entries[].from.mode` | integer | P | 0.46.0 |  |
| `entries[].from.size` | integer | P | 0.46.0 |  |
| `entries[].from_path` | string | A | 0.46.0 | A: present exactly when `status` is `renamed` |
| `entries[].hunks` | array | P | 0.46.0 |  |
| `entries[].hunks[]` | string | P | 0.46.0 | a unified hunk; its text is not promised |
| `entries[].minimal` | boolean | P | 0.46.0 | whether the hunks are a minimal edit |
| `entries[].path` | string | P | 0.46.0 |  |
| `entries[].status` | string | P | 0.46.0 | open: added, deleted, modified, renamed, mode, binary; `mode` is the same content with another mode (`hunks` is `[]`), `binary` a binary file whose content differs (ids and sizes, never bytes; `hunks` is `[]`); `symlink` is in the schema and no history reaches it today |
| `entries[].to` | object | A | 0.46.0 | A: absent exactly when `status` is `deleted` |
| `entries[].to.content_id` | string | A | 0.46.0 | [code] A: present exactly when `encoding` is `binary` |
| `entries[].to.encoding` | string | P | 0.46.0 | open: text, binary |
| `entries[].to.kind` | string | P | 0.46.0 | open: file |
| `entries[].to.mode` | integer | P | 0.46.0 |  |
| `entries[].to.size` | integer | P | 0.46.0 |  |
| `from` | object | P | 0.46.0 |  |
| `from.point` | string | P | 0.46.0 | the point as named; `worktree` for the worktree |
| `from.queued_patches` | integer | A | 0.46.0 | A: present exactly on the implicit left side of a bare `diff` (a point of the worktree) |
| `from.target_block_id` | string | N | 0.46.0 | the block id, or `worktree`; `null` for a branch never published |
| `schema_version` | string | P | 0.46.0 | closed: diff-report-v1 |
| `to` | object | P | 0.46.0 |  |
| `to.point` | string | P | 0.46.0 | the point as named; `worktree` for the worktree |
| `to.target_block_id` | string | N | 0.46.0 | the block id, or `worktree`; `null` for a branch never published |
| `unsupported_paths` | array | P | 0.46.0 |  |
| `unsupported_paths[]` | object | P | 0.46.0 |  |
| `unsupported_paths[].path` | string | P | 0.46.0 |  |
| `unsupported_paths[].refusal` | string | P | 0.46.0 | why `commit` would refuse this path; the prose is not promised |

## `doctor-report-v1`

**Command:** `prikk doctor --format json` (plain `doctor` only: the output of `doctor --repair-…` itself stays text, and `--format json` with a repair or recovery mode is a usage error). **Exit codes:** 0 healthy; 1 an error-severity issue (the report). **Since:** 0.60.0. What `doctor` found, with a typed `repair` beside each recommendation. **`verify` is a whole `verify-report-v1`** (the rows of that section; `null` when `doctor` did not run verification). **`repair` is typed where the recommendation is written, never read from its words:** the same object as `verify`'s `ways_out[].repair`. **`argv` is `prikk`'s arguments only and names no repository: run it in the repository whose report it is, the directory `doctor` ran in.** Adopting a key and `seal` are never an `argv`, and neither is anything that needs a value a person chooses. **`code` is open with no exception**; every `PRIKK-*` code `doctor` can print is listed below, and a test holds the list against the sources (one listed code, `PRIKK-VERIFY-REF-LEGACY-LOG-LEADS`, is named in the sources and printed by no state: see under the list).

| path | type | presence | since | notes |
|---|---|---|---|---|
| `healthy` | boolean | P | 0.60.0 | true exactly when no issue has severity `error`; the exit code is `0` then and `1` otherwise |
| `issues` | array | P | 0.60.0 | in the order the text prints them |
| `issues[]` | object | P | 0.60.0 |  |
| `issues[].code` | string | P | 0.60.0 | open with no exception: a release may add a code, naming it in `### Output changes`; a consumer that does not know one treats it by its `severity` |
| `issues[].message` | string | P | 0.60.0 | prose, not promised |
| `issues[].recommendation` | string | P | 0.60.0 | the sentence the text prints after `recommendation:`; prose, not promised, and **never read for the repair** |
| `issues[].repair` | object | N | 0.60.0 | the typed repair; `null` for advice that types no action ("preserve the repository"). **Non-null for every issue whose recommendation tells a user to run a command to repair it: a `command` where the command is a repair of a store state a machine may run, `manual` where it needs a decision or a value a person chooses.** `null` where the sentence names a command only as information (a read such as `prikk verify`, or one it says is not needed) |
| `issues[].repair.action` | string | P | 0.60.0 | closed: command, sound-copy, wait, manual; **`prikk` never runs a repair** |
| `issues[].repair.argv` | array | P | 0.60.0 | `prikk`'s arguments only, never a program name or a shell string; empty unless `action` is `command`. **A `command` repair is a repair of a store state that a machine may run.** `doctor --repair-index`, `doctor --repair-wal-tail`, `doctor --repair-pointer-index-tail` and `doctor --repair-tails` are four of them; others are, for example, `doctor --rebuild-pointer-index`, `doctor --rebuild-caches`, `received remove <ref>` and `ref complete <ref>` |
| `issues[].repair.argv[]` | string | P | 0.60.0 | one argument |
| `issues[].repair.plan_first` | boolean | P | 0.60.0 | **true means run it with `--plan-only` first;** true for `doctor --repair-tails` and false for `doctor --repair-index`, `doctor --repair-wal-tail` and `doctor --repair-pointer-index-tail`; read the field for every other repair |
| `issues[].severity` | string | P | 0.60.0 | closed: info, warning, error |
| `schema_version` | string | P | 0.60.0 | closed: doctor-report-v1 |
| `summary` | object | P | 0.60.0 | counts that add up: `errors + warnings + info == total == the length of issues`, and each is the number of issues of that severity |
| `summary.errors` | integer | P | 0.60.0 |  |
| `summary.info` | integer | P | 0.60.0 |  |
| `summary.total` | integer | P | 0.60.0 |  |
| `summary.warnings` | integer | P | 0.60.0 |  |
| `verify` | object | N | 0.60.0 | a whole `verify-report-v1`; `null` when `doctor` did not run verification |

### The codes `doctor` can print

Its own (`PRIKK-DOCTOR-*`) and the ones it passes through from `verify`. **Generated from the sources, one line per code, and held against them by test** (`j3b_doctor_json`).

<!-- doctor-codes -->
- `PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS`
- `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED`
- `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED-DEBRIS`
- `PRIKK-DOCTOR-ACTIVE-REF-METADATA-MISSING`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-ACKNOWLEDGED-LOSS`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-DAMAGED`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-OWNERSHIP-MISSING`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-STALE`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-SUBSTITUTED-RECORD`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-UNKNOWN`
- `PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-UNREADABLE`
- `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-DEBRIS`
- `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MALFORMED`
- `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MALFORMED-DEBRIS`
- `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MISSING`
- `PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-UNREADABLE`
- `PRIKK-DOCTOR-ACTIVE-SESSION-WAL-TRAILING-PARTIAL`
- `PRIKK-DOCTOR-ACTIVE-SESSION-WAL-UNREADABLE`
- `PRIKK-DOCTOR-ACTIVE-WAL-ORDERING`
- `PRIKK-DOCTOR-ANCHOR-NOT-READ`
- `PRIKK-DOCTOR-APPENDED-FILE-INTERIOR-DAMAGE`
- `PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL`
- `PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE`
- `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE`
- `PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-LOSS`
- `PRIKK-DOCTOR-COMMIT-WITNESS-DAMAGED`
- `PRIKK-DOCTOR-COMMIT-WITNESS-OWNERSHIP-MISSING`
- `PRIKK-DOCTOR-COMMIT-WITNESS-STALE`
- `PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-EARLIER-RECORD`
- `PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-RECORD`
- `PRIKK-DOCTOR-COMMIT-WITNESS-UNKNOWN`
- `PRIKK-DOCTOR-CURRENT-BRANCH`
- `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED`
- `PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS`
- `PRIKK-DOCTOR-GENERATION-LOG-DEDUCED`
- `PRIKK-DOCTOR-HELD-LOCK`
- `PRIKK-DOCTOR-INTERRUPTED-IMPORT`
- `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`
- `PRIKK-DOCTOR-LIFECYCLE-CACHE-DIVERGENCE`
- `PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE`
- `PRIKK-DOCTOR-MISSING-REQUIRED-DIRECTORY`
- `PRIKK-DOCTOR-NON-ASCII-PATH-IN-OLD-FORMAT`
- `PRIKK-DOCTOR-OBJECT-CONNECTIVITY`
- `PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL`
- `PRIKK-DOCTOR-OBJECT-INDEX-INTERIOR-DAMAGE`
- `PRIKK-DOCTOR-OBJECT-INDEX-TRAILING-PARTIAL`
- `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND`
- `PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE`
- `PRIKK-DOCTOR-POINTER-INDEX-TRAILING-PARTIAL`
- `PRIKK-DOCTOR-PROVISIONAL-WORKTREE`
- `PRIKK-DOCTOR-RECEIVED-INDEX-INTERIOR-DAMAGE`
- `PRIKK-DOCTOR-RECEIVED-REF-DAMAGED`
- `PRIKK-DOCTOR-REQUIRED-DIRECTORY-UNREADABLE`
- `PRIKK-DOCTOR-REQUIRED-DIRECTORY-WRONG-TYPE`
- `PRIKK-DOCTOR-RETIRED-SLOT-TAIL`
- `PRIKK-DOCTOR-SEALED-PATH-COLLISION`
- `PRIKK-DOCTOR-STALE-TEMP-FILES`
- `PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`
- `PRIKK-DOCTOR-TRUST-POLICY-INTERIOR-DAMAGE`
- `PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED`
- `PRIKK-DOCTOR-UNJUDGEABLE-TEMP-FILES`
- `PRIKK-DOCTOR-UNREACHED-CONTENT`
- `PRIKK-DOCTOR-UNREACHED-OBJECT`
- `PRIKK-DOCTOR-UNREFERENCED-REMNANT`
- `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-INCOMPLETE`
- `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-OUTSIDE-VERSION-RULE`
- `PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE`
- `PRIKK-DOCTOR-VERIFY-ERROR`
- `PRIKK-DOCTOR-VERIFY-OBJECT-INCOMPLETE`
- `PRIKK-DOCTOR-VERIFY-OBJECT-OUTSIDE-VERSION-RULE`
- `PRIKK-DOCTOR-VERIFY-OK`
- `PRIKK-DOCTOR-VERIFY-HISTORY-NOT-REPLAYED`
- `PRIKK-DOCTOR-VERIFY-REF-FILE-INCOMPLETE`
- `PRIKK-DOCTOR-VERIFY-REF-ITEM-INCOMPLETE`
- `PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE`
- `PRIKK-DOCTOR-VERIFY-WAL-RECORD-INCOMPLETE`
- `PRIKK-DOCTOR-WAL-TRAILING-PARTIAL`
- `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`
- `PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED`
- `PRIKK-TRUST-CHAIN-BROKEN`
- `PRIKK-TRUST-CHAIN-NEWER`
- `PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE`
- `PRIKK-TRUST-POLICY-INVALID`
- `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`
- `PRIKK-TRUST-PUBLICATION-UNTRUSTED`
- `PRIKK-TRUST-RECEIVED-UNADOPTED`
- `PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD`
- `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`
- `PRIKK-TRUST-TRANSITION-INVALID`
- `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`
- `PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`
- `PRIKK-VERIFY-REF-DIVERGENCE`
- `PRIKK-VERIFY-REF-LEGACY-LOG-LEADS`
- `PRIKK-VERIFY-REF-POINTER-LEADS-LOG`
- `PRIKK-VERIFY-REF-POINTER-MISSING`
- `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT`
- `PRIKK-VERIFY-SIGNATURE-DUPLICATE`
- `PRIKK-VERIFY-SIGNATURE-MALFORMED`
- `PRIKK-VERIFY-SIGNATURE-NONCANONICAL-ORDER`
<!-- /doctor-codes -->

**Three of the codes are not `doctor`'s own finding lists but reach it from `verify`:** `PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD` (severity `error`, repair `manual`, 0.71.0: an object a local ref reaches is signed by a retired key, and this repository does not hold a block the retirement's point names, so *whether the point reaches it* is **not known here**, which is not *no*; nothing is damaged; the finding names the ref the point lists that is not held, with its block, and says the key was retired; the way on is a delivery that holds it (no key needed), and where the point also names a ref that is held, **if it is not a branch you are given, or whoever retired the key says so, treat the object as signed after the retirement** (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`'s way on); the same finding is an item of `verify`'s `publication_trust_issues[]`), `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` (severity `error`, repair `manual`: a key was retired from a point and a ref's history passes through an object it signed after it; the same finding is an item of `verify`'s `publication_trust_issues[]`) and `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` (severity `info`, repair `wait`: a publication still running; `verify`'s `ref_publication_issues[]` item has `blocking: false`). The block lists them since 0.69.0, held against `trust/retired.rs` and `refs/in_flight.rs` as the others are held against their files.

**One listed code is printed by no state.** `PRIKK-VERIFY-REF-LEGACY-LOG-LEADS` is on the list because the sources name it, and the check that would print it belonged to a format prikk does not read: no repository prikk reads can show it.

**One code, several cases.** A code names what a finding is about, and its `message` says which case it is. `PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED`
(the cache of history already judged clean) covers three since 0.67.0, each in its own words: the file is **damaged** (*… is damaged: …*, the repair
`doctor --rebuild-caches`); what is at its path is **not a file** (*… holds a directory, not the file prikk keeps there: …*, no repair); and what is at
its path **could not be inspected** (*… could not be inspected (\<why\>): …*, the repair a person's). Read the `message` and `repair`, not the code alone.

## `extract-report-v1`

**Command:** `prikk extract <dir> --format json` (also `--plan-only`). **Exit codes:** 0. **Since:** 0.54.0. What an extract wrote, or with `--plan-only` would write.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `chain` | array | P | 0.56.0 | the claim chain from the root link to the foot; empty for a ref or block |
| `chain[]` | object | P | 0.56.0 |  |
| `chain[].claim_id` | string | P | 0.56.0 |  |
| `chain[].other_candidates` | array | P | 0.56.0 |  |
| `chain[].other_candidates[]` | object | P | 0.56.0 | [code] {claim_id, signature: {outcome, key_id}}: a losing candidate that recognizes the same block |
| `chain[].other_candidates[].claim_id` | string | P | 0.56.0 | [code] the candidate |
| `chain[].other_candidates[].signature` | object | P | 0.56.0 | [code] as `chain[].signature` |
| `chain[].other_candidates[].signature.key_id` | string | N | 0.56.0 | [code] `null` when no key is named |
| `chain[].other_candidates[].signature.outcome` | string | P | 0.56.0 | [code] open: sound, unverifiable, invalid |
| `chain[].parent_block_ids` | array | P | 0.56.0 |  |
| `chain[].parent_block_ids[]` | string | P | 0.56.0 |  |
| `chain[].signature` | object | P | 0.56.0 |  |
| `chain[].signature.key_id` | string | N | 0.56.0 | `null` when no key is named |
| `chain[].signature.outcome` | string | P | 0.56.0 | open: sound, unverifiable, invalid |
| `chain[].target_block_id` | string | P | 0.56.0 |  |
| `chain_signature` | string | N | 0.56.0 | open: sound, unverifiable, invalid; the weakest link's outcome; `null` when there is no chain |
| `claim_parent_block_id` | string | N | 0.54.0 | the claim's declared parent block (`--claim`); `null` otherwise |
| `extract_repository` | string | P | 0.54.0 |  |
| `file_count` | integer | P | 0.54.0 |  |
| `largest_file_bytes` | integer | P | 0.54.0 |  |
| `point` | string | P | 0.54.0 |  |
| `point_kind` | string | P | 0.54.0 | closed: ref, block, claim |
| `provisional` | boolean | P | 0.54.0 |  |
| `schema_version` | string | P | 0.54.0 | closed: extract-report-v1 |
| `target_block_id` | string | P | 0.54.0 |  |
| `total_bytes` | integer | P | 0.54.0 |  |
| `written` | boolean | P | 0.54.0 | false with `--plan-only` |

## `format-show-v1`

**Command:** `prikk format show [path] --format json`. **Exit codes:** 0; a refusal is `refusal-v1` (exit 1: a lost or damaged marker, a number this prikk does not read, or no repository, with the ids every other reader gives them). **Since:** 0.62.0. The repository's format, **read-only**: it opens the repository as every reader does and reads the marker (no `verify`, no lock, no write), so it is cheap enough to run before every delivery.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `current` | integer | P | 0.62.0 | the default format: the one `init` makes (10), so a script can decide without knowing which prikk it runs. It is not the newest format this prikk reads (12): `format` can be higher than `current` |
| `format` | integer | P | 0.62.0 | the repository's format: 6, 7, 8, 9, 10, 11 or 12 (11 only after `prikk format upgrade --to 11`, 0.69.0; 12 only after `prikk format upgrade --to 12`, 0.72.0) |
| `schema_version` | string | P | 0.62.0 | closed: format-show-v1 |

## `init-v1`

**Command:** `prikk init [path] [--repository-format 8|9|10] --format json`. **Exit codes:** 0. **Since:** 0.62.0. What `init` made, or found: **the format of the repository** (`--repository-format` asks for 8, 9 or 10; without it 10; over an existing repository, its own, and an ask that differs is refused before anything is written).

| path | type | presence | since | notes |
|---|---|---|---|---|
| `format` | integer | P | 0.62.0 | the repository's format after the command: 8, 9 or 10 for one `init` made, whatever it was for an existing one |
| `schema_version` | string | P | 0.62.0 | closed: init-v1 |

## `key-status-v1`

**Command:** `prikk key status --format json`. **Exit codes:** 0. **Since:** 0.41.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `roles` | array | P | 0.41.0 |  |
| `roles[]` | object | P | 0.41.0 |  |
| `roles[].binding` | string | N | 0.41.0 | open: unrecorded, matches, mismatch, not-adopted; `null` when not computed |
| `roles[].key_id` | string | P | 0.41.0 |  |
| `roles[].key_id_source` | string | P | 0.41.0 | open: default, key-file, environment; `key-file` is a shipped spelling |
| `roles[].path` | string | P | 0.41.0 |  |
| `roles[].public_key` | string | N | 0.41.0 | `null` when the seed cannot be read |
| `roles[].reason` | string | N | 0.41.0 | why the key is unusable (`missing`, `override-missing`, `undecodable`, `key-id-file-mismatch`, `readable-by-others (mode …)`), else `null`; open |
| `roles[].retired` | boolean | N | 0.72.0 | **whether this repository retired this AUTHOR key**, by its id or by the key the seed derives (`prikk trust author retire`, format 12); `null` for the maintainer role and where there is no repository to ask |
| `roles[].role` | string | P | 0.41.0 | open: author, maintainer |
| `roles[].source` | string | P | 0.41.0 | open: key-directory, seed-file-override |
| `roles[].temporary_files` | array | P | 0.61.0 | **the paths of the temporary files a `setup` or `key generate` that stopped left beside this key** (`<seed>.tmp.<pid>.<nanos>`, `<key-id file>.tmp.…`); empty when there is none. **No prikk command deletes key material**: they are the user's to look at and remove (0.61.0) |
| `roles[].temporary_files[]` | string | P | 0.61.0 | [code] one path |
| `roles[].usable` | boolean | P | 0.41.0 |  |
| `schema_version` | string | P | 0.41.0 | closed: key-status-v1 |

## `log-report-v1`

**Command:** `prikk log --format json`. **Exit codes:** 0. **Since:** 0.39.0. A ref's published history, newest first.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `blocks` | array | P | 0.39.0 |  |
| `blocks[]` | object | P | 0.39.0 |  |
| `blocks[].block_id` | string | P | 0.39.0 |  |
| `blocks[].kind` | string | P | 0.39.0 | open: Root, Normal, Merge; these capitalised spellings are shipped |
| `blocks[].operations` | array | A | 0.60.0 | A: **present exactly when `--paths` was given and the block has one starting state** (what `show` answers); **never `null`**. A block with none (more than one parent and no mainline) has no `operations` key: its `kind` says why, and `show` refuses it too. **Without `--paths` no block has it and the document is the one `log` printed before, plus `truncated`.** `--paths` reads a ref this repository published and refuses a received one (`prikk show <block>` per block there). One replay for the whole listing, not one per block; what it costs is measured in [History Inspection](commands/read.md#log) |
| `blocks[].operations[]` | object | P | 0.60.0 | one per operation, in the block's patch order: **the `kind` and `paths` `show` prints for it, and no `content`**; a test holds the equality on a history with every kind and a merge |
| `blocks[].operations[].kind` | string | P | 0.60.0 | open: create-file, edit-text, delete-node, replace-binary, rename-path, change-perm, create-symlink; as `show`'s `operations[].kind` |
| `blocks[].operations[].patch_id` | string | P | 0.60.0 | the patch the operation is in |
| `blocks[].operations[].paths` | array | P | 0.60.0 | one path, or two for `rename-path` (old, new) |
| `blocks[].operations[].paths[]` | object | P | 0.60.0 | a path is `{path}` or `{unresolved_node_id, reason}`, as in `show` |
| `blocks[].operations[].paths[].path` | string | A | 0.60.0 | A: **a path is `{path}` or `{unresolved_node_id, reason}`**: `path` is present exactly when the node resolved; otherwise `unresolved_node_id` and `reason` are |
| `blocks[].operations[].paths[].reason` | string | A | 0.60.0 | [code] A: present exactly with `unresolved_node_id`; it may be `null` there, when no reason is known |
| `blocks[].operations[].paths[].unresolved_node_id` | string | A | 0.60.0 | [code] A: present exactly when `path` is absent |
| `blocks[].parent_block_ids` | array | P | 0.56.0 |  |
| `blocks[].parent_block_ids[]` | string | P | 0.56.0 |  |
| `blocks[].parent_count` | integer | P | 0.39.0 |  |
| `blocks[].patch_count` | integer | P | 0.39.0 |  |
| `blocks[].patch_messages` | array | P | 0.39.0 |  |
| `blocks[].patch_messages[]` | object | P | 0.39.0 |  |
| `blocks[].patch_messages[].message` | string | P | 0.39.0 |  |
| `blocks[].patch_messages[].patch_id` | string | P | 0.39.0 |  |
| `blocks[].previous_ref_state_id` | string | N | 0.39.0 | `null` for the first ref state |
| `blocks[].recognized_by` | array | P | 0.60.0 | **who first sealed the block, from the claim container that already holds it** (RFC 172 E): one item per held claim that recognizes the block, in claim-id order; **empty when none does; always written**. An array serves one claim or several, so a consumer never meets a `null`: one claim on every honest path, several when the container holds more than one for the same block. **No claim-format change.** The text prints one `recognized by <key id> (<outcome>)` line per claim. It costs one Ed25519 verification per listed block's claim, and none for a block `--limit` leaves out; measured in [History Inspection](commands/read.md#log) |
| `blocks[].recognized_by[]` | object | P | 0.60.0 | [code] here; held by `j2d_recognized_by`: `{claim_id, signature: {outcome, key_id}}`, the shape `extract`'s `chain[].other_candidates[]` ships |
| `blocks[].recognized_by[].claim_id` | string | P | 0.60.0 | [code] here; held by `j2d_recognized_by` |
| `blocks[].recognized_by[].signature` | object | P | 0.60.0 | [code] here; held by `j2d_recognized_by` |
| `blocks[].recognized_by[].signature.key_id` | string | N | 0.60.0 | [code] here; held by `j2d_recognized_by`. `null` for a claim that carries no MAINTAINER signature |
| `blocks[].recognized_by[].signature.outcome` | string | P | 0.60.0 | [code] here; held by `j2d_recognized_by`. open: sound, unverifiable, invalid; **not on the consumers' closed list** |
| `blocks[].ref_state_id` | string | P | 0.39.0 |  |
| `blocks[].required_attestation_count` | integer | P | 0.39.0 |  |
| `blocks[].rollback_block` | boolean | P | 0.39.0 | true for a block that records a rollback |
| `blocks[].rollback_patch_count` | integer | P | 0.39.0 |  |
| `blocks[].sealed_by` | array | P | 0.39.0 |  |
| `blocks[].sealed_by[]` | string | P | 0.39.0 |  |
| `blocks[].update_seq` | integer | P | 0.39.0 |  |
| `current_branch` | string | N | 0.42.0 | the branch `.prikk/current-branch` names, **open or closed** (0.66.0; `null` on a closed one before). `null` means one thing: the pointer names a branch that does not exist, or cannot be read. On a closed branch no command defaults to it, and a writer given it as `--ref` refuses (exit `1`) with the closed-branch sentence, as a plain `commit` does (`seal` with nothing queued says there is nothing to seal instead); `branch-closed` is that refusal's id, which no writer prints yet (none has a `--format json` form) |
| `ref` | string | P | 0.39.0 | the ref that was read |
| `repository` | string | P | 0.39.0 |  |
| `schema_version` | string | P | 0.39.0 | closed: log-report-v1 |
| `truncated` | boolean | P | 0.60.0 | **true exactly when the ref's history holds more blocks than were listed** (`--limit`; with `--after`, the blocks after that one): a history of exactly `--limit` blocks is `false`, and `--limit 0` on a history with any block is `true`. Text: unchanged, it prints no such line |

## `merge-plan-v1`

**Command:** `prikk merge-plan --format json` (`merge-evidence` has no JSON form and stays text). **Exit codes:** 0 (a blocked plan is a successful plan: the status says it is blocked). **Since:** 0.60.0. A read-only plan for a merge: what the two sides do to the baseline, and whether the evidence proves the merge may be executed. **Nothing is written.** **`action_message` is prikk's own words for the next step** (the text's `action:` line, which a screen shows): prose, never promised in its wording, so show it and never paraphrase it; `action` is the closed id to branch on. **The text-to-JSON mapping table is below the schema table:** the text prints `status: BlockedConflict`, the document says `blocked-conflict`.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `action` | string | P | 0.60.0 | closed: review-then-merge, inspect-conflict, inspect-ordering, inspect-unsupported, inspect-deferred, inspect-mismatch, select-valid-candidates, repair-evidence |
| `action_message` | string | P | 0.60.0 | prikk's own words for the next step, the text's `action:` line; **prose, not promised in its wording** |
| `baseline_block_id` | string | P | 0.60.0 | the baseline the plan used: the block `--baseline-block` gave or, since 0.68.0 when it is left out, the newest block both sides reach (the text's `baseline block:` line says which; no field does) |
| `items` | array | P | 0.60.0 | the report's items, in the text's order; may be empty |
| `items[]` | object | P | 0.60.0 |  |
| `items[].evidence_scope` | string | N | 0.60.0 | open: sealed-baseline, sealed-candidate, unsealed-candidate; `null` when the item names none |
| `items[].operation` | object | N | 0.60.0 | the operation the item is about (the left one for `cross`); `null` for a `report` item |
| `items[].operation.asserted_by` | string | N | 0.60.0 | **the AUTHOR key id that asserted a `rename-path`** (a rename is a claim by its signer); `null` for every other kind |
| `items[].operation.folded_through` | object | N | 0.60.0 | when the evidence judged a run of this side's operations on one node as their net effect, the run's last operation (`index` and `op_seq` name its first); `null` for an operation judged on its own |
| `items[].operation.folded_through.index` | integer | P | 0.60.0 | [code] zero-based index of the run's last operation |
| `items[].operation.folded_through.op_seq` | integer | N | 0.60.0 | [code] its sequence number |
| `items[].operation.index` | integer | P | 0.60.0 | zero-based position in its side |
| `items[].operation.kind` | string | P | 0.60.0 | open: create-file, delete-node, edit-text, replace-binary, rename-path, change-perm, create-symlink; the spelling `show` uses |
| `items[].operation.op_seq` | integer | N | 0.60.0 | one-based sequence recorded by the patch |
| `items[].operation.path` | string | N | 0.60.0 | the repository-relative path, when the operation has a safe one |
| `items[].outcome` | string | P | 0.60.0 | closed: confluent, conflict, ordered-dependency, unsupported, deferred, not-confluent, invalid-candidate, evidence-failure; the same ids as the document's `outcome` |
| `items[].peer_operation` | object | N | 0.60.0 | the right-hand operation of a `cross` item; `null` otherwise |
| `items[].peer_operation.asserted_by` | string | N | 0.60.0 | as `items[].operation.asserted_by` |
| `items[].peer_operation.folded_through` | object | N | 0.60.0 | as `items[].operation.folded_through` |
| `items[].peer_operation.index` | integer | P | 0.60.0 | as `items[].operation.index` |
| `items[].peer_operation.kind` | string | P | 0.60.0 | open: create-file, delete-node, edit-text, replace-binary, rename-path, change-perm, create-symlink; as `items[].operation.kind` |
| `items[].peer_operation.op_seq` | integer | N | 0.60.0 | as `items[].operation.op_seq` |
| `items[].peer_operation.path` | string | N | 0.60.0 | as `items[].operation.path` |
| `items[].proof_phase` | string | P | 0.60.0 | open: classification, replay-both-orders, flatness, final-state-comparison |
| `items[].reason_code` | string | P | 0.60.0 | open: proven_confluent, pair_conflict, ordered_dependency, unsupported_operation, same_node_text_transform_deferred, sequence_internal_dependency_deferred, pair_replay_failed, final_state_mismatch, missing_required_evidence, malformed_required_evidence, wrong_type_required_evidence, unreadable_required_evidence, invalid_unsealed_candidate, insufficient_unsealed_candidate_evidence; the underscore spellings are shipped |
| `items[].side` | string | P | 0.60.0 | closed: left, right, cross, report; `cross` is a pair, one operation from each side |
| `items[].witness_kind` | string | N | 0.60.0 | the specific reason two operations conflict or order (the text does not print it); `null` for an item with no witness; open, kebab |
| `items[].witness_node_id` | string | N | 0.60.0 | the node identity two conflicting operations both act on, as 64 hex digits, when the witness recorded one |
| `items[].witness_path` | string | N | 0.60.0 | the path the conflicting operations share, when the witness recorded one |
| `left` | object | P | 0.60.0 | the left side: what was asked for and the block it resolved to |
| `left.operation_count` | integer | P | 0.60.0 | operations on the left side |
| `left.selector` | string | P | 0.60.0 | what was asked for, as the text prints it (`ref heads/main` or `block <id>`) |
| `left.target_block_id` | string | P | 0.60.0 | the block the selector resolved to |
| `outcome` | string | P | 0.60.0 | closed: confluent, conflict, ordered-dependency, unsupported, deferred, not-confluent, invalid-candidate, evidence-failure; the text's `evidence outcome:` |
| `reason` | string | N | 0.60.0 | the first item's reason code (the text's `reason:`); `null` when the report has no item (the text prints `<none>`); open |
| `right` | object | P | 0.60.0 | the right side |
| `right.operation_count` | integer | P | 0.60.0 | operations on the right side since the baseline. **`0` means exactly that the right side has nothing to adopt** (from 0.60.0): a `merge` of it refuses, and the plan says so in `action_message` (*nothing to merge: …*, since 0.69.0) under the same `action` id, `review-then-merge`; there is no other value for it. From 0.69.0 a patch both sides hold is not counted. Held by a test over a right side with no patch, one operation, several (in one patch and in two), a shared patch and a criss-cross |
| `right.selector` | string | P | 0.60.0 | as `left.selector` |
| `right.target_block_id` | string | P | 0.60.0 | as `left.target_block_id` |
| `schema_version` | string | P | 0.60.0 | closed: merge-plan-v1 |
| `status` | string | P | 0.60.0 | closed: confluent-subset, blocked-conflict, blocked-ordered-dependency, blocked-unsupported, blocked-deferred, blocked-not-confluent, blocked-invalid-candidate, blocked-evidence-failure |

### The text-to-JSON mapping

What the text prints, and the ids the document carries. **Generated from the one table the text itself is read from** (`MERGE_PLAN_ROWS`), and held against it by test (`j4a_merge_plan_json`). The same ids are an `items[].outcome`.

<!-- merge-plan-table -->
- text `evidence outcome: Confluent` → `outcome` `confluent`; text `status: ConfluentSubset` → `status` `confluent-subset`; `action` `review-then-merge`, with `action_message` "review the evidence, then run 'prikk merge' to execute" (today's wording; **0.69.0:** where the right side holds no patch the left lacks since the baseline, so a `merge` of it has nothing to adopt and refuses, the id is the same and `action_message` says "nothing to merge: the right side holds no patch the left lacks since the baseline, so a merge of it into the left has nothing to adopt")
- text `evidence outcome: Conflict` → `outcome` `conflict`; text `status: BlockedConflict` → `status` `blocked-conflict`; `action` `inspect-conflict`, with `action_message` "inspect evidence; conflict resolution is not implemented" (today's wording)
- text `evidence outcome: OrderedDependency` → `outcome` `ordered-dependency`; text `status: BlockedOrderedDependency` → `status` `blocked-ordered-dependency`; `action` `inspect-ordering`, with `action_message` "inspect ordering evidence; execution ordering policy is not implemented" (today's wording)
- text `evidence outcome: Unsupported` → `outcome` `unsupported`; text `status: BlockedUnsupported` → `status` `blocked-unsupported`; `action` `inspect-unsupported`, with `action_message` "inspect unsupported operation evidence" (today's wording)
- text `evidence outcome: Deferred` → `outcome` `deferred`; text `status: BlockedDeferred` → `status` `blocked-deferred`; `action` `inspect-deferred`, with `action_message` "inspect deferred design evidence" (today's wording)
- text `evidence outcome: NotConfluent` → `outcome` `not-confluent`; text `status: BlockedNotConfluent` → `status` `blocked-not-confluent`; `action` `inspect-mismatch`, with `action_message` "inspect replay/final-state mismatch evidence" (today's wording)
- text `evidence outcome: InvalidCandidate` → `outcome` `invalid-candidate`; text `status: BlockedInvalidCandidate` → `status` `blocked-invalid-candidate`; `action` `select-valid-candidates`, with `action_message` "select valid sealed candidates before planning" (today's wording)
- text `evidence outcome: EvidenceFailure` → `outcome` `evidence-failure`; text `status: BlockedEvidenceFailure` → `status` `blocked-evidence-failure`; `action` `repair-evidence`, with `action_message` "repair or verify repository evidence before planning" (today's wording)
<!-- /merge-plan-table -->

## `patch-plan-content-v1`

**Command:** `prikk checkout --patch-plan --content-path <p> --format json`. **Exit codes:** 0 (a path that is not there is listed in `not_found`, still exit 0). **Since:** 0.37.0. The content of the requested paths at a replayed point.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `content` | array | P | 0.37.0 |  |
| `content[]` | object | P | 0.37.0 |  |
| `content[].content` | object | P | 0.37.0 |  |
| `content[].content.blob_id` | string | A | 0.37.0 | A: present exactly when `kind` is `binary` |
| `content[].content.kind` | string | P | 0.37.0 | closed: text, binary, opaque |
| `content[].content.size` | integer | A | 0.37.0 | A: present exactly when `kind` is `binary` or `opaque` |
| `content[].content.text` | string | A | 0.37.0 | A: present exactly when `kind` is `text` |
| `content[].mode` | integer | P | 0.37.0 |  |
| `content[].path` | string | P | 0.37.0 |  |
| `coverage` | object | P | 0.37.0 |  |
| `coverage.applied_operation_kinds` | array | P | 0.37.0 |  |
| `coverage.applied_operation_kinds[]` | string | P | 0.37.0 | open: create-file, delete-node, edit-text, rename-path, change-perm, replace-binary |
| `coverage.walk` | string | P | 0.37.0 | open: single-parent |
| `not_found` | array | P | 0.37.0 |  |
| `not_found[]` | string | P | 0.37.0 | a requested path with no file at the point |
| `ref` | string | P | 0.37.0 |  |
| `schema_version` | string | P | 0.37.0 | closed: patch-plan-content-v1 |
| `target_block_id` | string | P | 0.37.0 |  |

## `path-content-v1`

**Command:** `prikk cat --path <p> --format json`. **Exit codes:** 0. **Since:** 0.46.0. One file at a point, as metadata; the bytes are never in the document.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `content_id` | string | A | 0.46.0 | A: present exactly when `encoding` is `binary` |
| `encoding` | string | P | 0.46.0 | open: text, binary |
| `kind` | string | P | 0.46.0 | closed: file |
| `mode` | integer | P | 0.46.0 |  |
| `path` | string | P | 0.46.0 |  |
| `point` | string | P | 0.46.0 |  |
| `schema_version` | string | P | 0.46.0 | closed: path-content-v1 |
| `size` | integer | P | 0.46.0 |  |
| `target_block_id` | string | N | 0.46.0 | `null` for a branch never published |

## `prepo-export-report-v1`

**Command:** `prikk archive export <file> --format json`. **Exit codes:** 0. **Since:** 0.51.0. The `prepo-` prefix is a shipped spelling (the project's earlier name).

| path | type | presence | since | notes |
|---|---|---|---|---|
| `left_out` | object | P | 0.71.0 | **what the export left out of the copy** (an added field: a `-v1` document changes only additively). The copy holds what the repository **reaches**: what `verify` lists as `unreached_objects` is left out, and `prikk verify` lists the same objects |
| `left_out.accepted_unsealed_patches` | integer | P | 0.71.0 | patches that were accepted (`prikk sync accept`) and are not yet sealed, which **are** carried; `prikk sync pending` lists them |
| `left_out.taken_back_claims` | integer | P | 0.72.0 | recognition claims left out because `prikk sync unaccept` took them back (format 12): they are not carried, and the patches and blobs only they reach are in `total`. `0` below format 12 and where nothing was taken back |
| `left_out.by_kind` | object | P | 0.71.0 | `total`, by the object type of what was left out; every type is present, 0 included |
| `left_out.by_kind.attestation` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.by_kind.blob` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.by_kind.block` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.by_kind.patch` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.by_kind.recognition-claim` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.by_kind.ref-state` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.by_kind.tag` | integer | P | 0.71.0 | objects of this type left out |
| `left_out.earlier_records` | integer | P | 0.71.0 | earlier records of one block or ref-state that a later record of the same id replaces (`verify` judges the later one), left out |
| `left_out.filtered` | boolean | P | 0.71.0 | `false`: the walk of what the repository reaches could not be finished or something it relies on is damaged (a record that does not parse and that the object index names, an index entry whose record is not there, an object that cannot be read or is named and not held (**not** the old content a file delete records: that is a statement replay checks, and after text edits no blob holds it), a pointer or index file that cannot be read or does not agree with the ref log, a received index whose file is gone), so **nothing was left out** and the archive is a copy of everything the repository holds, damage included; content that was taken back may be in it. The leftover of a stopped write is not damage and does not make it `false` |
| `left_out.not_filtered_because` | string | N | 0.71.0 | the first thing the walk could not read or find; `null` when `filtered` is `true` |
| `left_out.cautions` | array | P | 0.71.0 | what the export could not tell **while it filtered**: a received index that ends in a partial record, or that holds no ref when no `received remove` emptied it or when a ref-state nothing reaches is not one a `received remove` took away, while such a ref-state was left out (a stopped import leaves the same bytes, so does damage); `[]` when there is nothing to say. Printed as `note: …` lines |
| `left_out.total` | integer | P | 0.71.0 | objects (records) that nothing reaches, left out: the number `prikk verify` prints as `unreached objects` for them (0 when `filtered` is `false`) |
| `objects` | object | P | 0.51.0 |  |
| `objects.attestation` | integer | P | 0.51.0 | objects of this type in the archive (0.71.0: what the export left out is not counted) |
| `objects.blob` | integer | P | 0.51.0 | objects of this type in the archive |
| `objects.block` | integer | P | 0.51.0 | objects of this type in the archive |
| `objects.patch` | integer | P | 0.51.0 | objects of this type in the archive |
| `objects.recognition-claim` | integer | P | 0.51.0 | objects of this type in the archive |
| `objects.ref-state` | integer | P | 0.51.0 | objects of this type in the archive |
| `objects.tag` | integer | P | 0.51.0 | objects of this type in the archive |
| `ok` | boolean | P | 0.51.0 |  |
| `output` | string | P | 0.51.0 |  |
| `refs` | object | P | 0.51.0 |  |
| `refs.local_branches` | integer | P | 0.51.0 |  |
| `refs.received` | integer | P | 0.51.0 |  |
| `refs.tags` | integer | P | 0.51.0 |  |
| `repository_format` | integer | P | 0.51.0 | the format number the archive declares: the repository's own for 6, 7 and 8, and **8 for a repository of format 9, 10, 11 or 12** ([archive format](archive-format.md)) |
| `schema_version` | string | P | 0.51.0 | closed: prepo-export-report-v1 |
| `tool_version` | string | P | 0.51.0 |  |
| `total_bytes` | integer | P | 0.51.0 |  |

## `prepo-import-report-v1`

**Command:** `prikk archive import <file> --format json`. **Exit codes:** 0. **Since:** 0.51.0. The `prepo-` prefix is a shipped spelling.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `already_imported` | boolean | P | 0.51.0 |  |
| `dropped_signatures` | array | P | 0.51.0 |  |
| `dropped_signatures[]` | object | P | 0.51.0 | [code] {object_type, object_id, key_id, reason} |
| `dropped_signatures[].key_id` | string | P | 0.51.0 | [code] a signature not stored |
| `dropped_signatures[].object_id` | string | P | 0.51.0 | [code] a signature not stored |
| `dropped_signatures[].object_type` | string | P | 0.51.0 | [code] a signature not stored |
| `dropped_signatures[].reason` | string | P | 0.51.0 | [code] a signature not stored; **one value for a key not adopted and for a key this repository retired** (the text of 0.70.0 says *retired here* for the second) |
| `landings` | array | P | 0.51.0 |  |
| `landings[]` | object | P | 0.51.0 |  |
| `landings[].adopted` | boolean | P | 0.51.0 |  |
| `landings[].already_here` | boolean | P | 0.70.0 | `true` for a tag found already held at the same block, and (4c-fix) for a branch that is at the archive's tip or ahead of it (its RefState chain contains the tip), under `--adopt`: nothing was written for it, `landed_as` is the local ref's name and `adopted` is `false`; `false` for every other landing |
| `landings[].class` | string | P | 0.56.0 | open: no-local-history, already-at-tip, rollback, fast-forward, diverged, does-not-connect. **What it compares:** the delivery against the **received pointer** it would replace (`remotes/…`), `no-local-history` where there is none. **For an `already_here` landing it compares against the local ref instead** (no pointer is involved): `already-at-tip` for a tag at the same block or a branch at the archive's tip, `rollback` for a branch that is ahead (the archive's tip is a strict ancestor of the local one) |
| `landings[].collision_target` | string | N | 0.51.0 | the block a colliding local branch points at; `null` otherwise |
| `landings[].completed_by_interrupted_run` | boolean | P | 0.56.0 |  |
| `landings[].landed` | boolean | P | 0.51.0 |  |
| `landings[].landed_as` | string | P | 0.51.0 |  |
| `landings[].publication_trusted` | boolean | P | 0.51.0 |  |
| `landings[].ref_name` | string | P | 0.51.0 |  |
| `landings[].ref_state_chain` | string | N | 0.56.0 | open: extends, older, unrelated |
| `landings[].remote_reason` | string | N | 0.51.0 | why a delivery was not adopted; `null` otherwise |
| `materialized_deleted_files` | integer | P | 0.56.0 |  |
| `materialized_into_worktree` | boolean | P | 0.56.0 |  |
| `materialized_unchanged_files` | integer | P | 0.56.0 | since 0.64.0 a file that already holds its bytes and its executable bit counts here whatever its other permission bits (0.63.0 counted a `0600` file as written) |
| `materialized_written_files` | integer | P | 0.56.0 |  |
| `merged_objects` | object | P | 0.51.0 |  |
| `merged_objects.attestation` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `merged_objects.blob` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `merged_objects.block` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `merged_objects.patch` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `merged_objects.recognition-claim` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `merged_objects.ref-state` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `merged_objects.tag` | integer | P | 0.51.0 | existing objects of this type that gained a signature |
| `missing_content` | array | P | 0.72.0 | the blobs the history needs and the archive does not carry: not damage, never part of `ok`; `[]` when none |
| `missing_content[]` | object | P | 0.72.0 | [code] {object_id, object_type, needed_by, needed_by_kind, block_id, needed_by_count} |
| `missing_content[].block_id` | string | N | 0.72.0 | [code] for a snapshot manifest, the block it belongs to; `null` for a patch |
| `missing_content[].needed_by` | string | P | 0.72.0 | [code] the first (by id) object that needs it |
| `missing_content[].needed_by_count` | integer | P | 0.72.0 | [code] how many reachable objects name it |
| `missing_content[].needed_by_kind` | string | P | 0.72.0 | [code] `patch` or `snapshot manifest` |
| `missing_content[].object_id` | string | P | 0.72.0 | [code] the missing blob |
| `missing_content[].object_type` | string | P | 0.72.0 | [code] always `blob` |
| `note` | string | N | 0.51.0 | prose, not promised; `null` when there is none |
| `ok` | boolean | P | 0.51.0 |  |
| `recorded_author_key_count` | integer | P | 0.51.0 |  |
| `resumed` | boolean | P | 0.51.0 |  |
| `schema_version` | string | P | 0.51.0 | closed: prepo-import-report-v1 |
| `written_objects` | object | P | 0.51.0 |  |
| `written_objects.attestation` | integer | P | 0.51.0 | new objects of this type |
| `written_objects.blob` | integer | P | 0.51.0 | new objects of this type |
| `written_objects.block` | integer | P | 0.51.0 | new objects of this type |
| `written_objects.patch` | integer | P | 0.51.0 | new objects of this type |
| `written_objects.recognition-claim` | integer | P | 0.51.0 | new objects of this type |
| `written_objects.ref-state` | integer | P | 0.51.0 | new objects of this type |
| `written_objects.tag` | integer | P | 0.51.0 | new objects of this type |

## `prepo-verify-report-v1`

**Command:** `prikk archive verify <file> --format json`. **Exit codes:** 0 consistent and nothing missing; 1 not consistent, **or** (0.72.0) the history needs a content the archive does not carry (`missing_content` is not empty; the last line is an `error:` that says to keep any older backup). `ok` is `false` exactly when the exit is 1; `structure.ok`, `closure.ok` do not change. **Since:** 0.51.0. The `prepo-` prefix is a shipped spelling.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `closure` | object | P | 0.51.0 |  |
| `closure.ok` | boolean | P | 0.51.0 |  |
| `damaged` | array | P | 0.51.0 |  |
| `damaged[]` | string | P | 0.51.0 | [code] a line of prose per damaged item; not promised |
| `interrupted_appends` | array | P | 0.51.0 |  |
| `interrupted_appends[]` | string | P | 0.51.0 | [code] a line of prose; not promised |
| `maintainer_keys` | array | P | 0.51.0 |  |
| `maintainer_keys[]` | object | P | 0.51.0 |  |
| `maintainer_keys[].key_id` | string | P | 0.51.0 |  |
| `maintainer_keys[].public_key` | string | P | 0.51.0 |  |
| `maintainer_keys[].status` | string | P | 0.51.0 | open, four shipped strings (the comma is part of them): `adopted`, `carried, not adopted`, `carried, conflicts with an adopted key`, `carried, not checked against a repository` (no repository here, or one that could not be read). **Judged against the repository `archive verify` is run from**, never against the archive's own record ([archive format](archive-format.md)) |
| `missing_content` | array | P | 0.72.0 | the blobs the history needs and the archive does not carry: not damage of the archive: `structure.ok` and `closure.ok` stay `true`, and `ok` is `false`; `[]` when none |
| `missing_content[]` | object | P | 0.72.0 | [code] {object_id, object_type, needed_by, needed_by_kind, block_id, needed_by_count} |
| `missing_content[].block_id` | string | N | 0.72.0 | [code] for a snapshot manifest, the block it belongs to; `null` for a patch |
| `missing_content[].needed_by` | string | P | 0.72.0 | [code] the first (by id) object that needs it |
| `missing_content[].needed_by_count` | integer | P | 0.72.0 | [code] how many reachable objects name it |
| `missing_content[].needed_by_kind` | string | P | 0.72.0 | [code] `patch` or `snapshot manifest` |
| `missing_content[].object_id` | string | P | 0.72.0 | [code] the missing blob |
| `missing_content[].object_type` | string | P | 0.72.0 | [code] always `blob` |
| `note` | string | N | 0.51.0 | prose, not promised; `null` when there is none |
| `ok` | boolean | P | 0.51.0 | the exit code's answer: `false` when the archive is not internally consistent, and (0.72.0) when `missing_content` is not empty |
| `repository_format` | integer | P | 0.51.0 | the format number the archive declares (the sending repository's; 8 for a format 9, 10, 11 or 12) |
| `schema_version` | string | P | 0.51.0 | closed: prepo-verify-report-v1 |
| `signatures` | object | P | 0.51.0 |  |
| `signatures.checked` | integer | P | 0.51.0 | a count of signatures, since 0.68.0; the ref log's are counted too, since 0.67.0 ([archive format](archive-format.md)) |
| `signatures.not_checked` | array | P | 0.51.0 |  |
| `signatures.not_checked[]` | string | P | 0.51.0 | [code] a line of prose; not promised |
| `signatures.not_checked_count` | integer | P | 0.51.0 | a count of signatures, since 0.68.0, equal to the length of `not_checked`; with `checked` and the length of `unresolvable` it adds up to every signature the archive carries |
| `signatures.note` | string | N | 0.51.0 | prose, not promised; `null` when there is none |
| `signatures.unresolvable` | array | P | 0.51.0 |  |
| `signatures.unresolvable[]` | string | P | 0.51.0 | [code] a line of prose; not promised |
| `structure` | object | P | 0.51.0 |  |
| `structure.ok` | boolean | P | 0.51.0 |  |
| `tool_version` | string | P | 0.51.0 |  |
| `unreached_outside_version_rule` | array | P | 0.57.0 |  |
| `unreached_outside_version_rule[]` | string | P | 0.57.0 | [code] an object id |
| `unreferenced_remnants` | array | P | 0.52.0 |  |
| `unreferenced_remnants[]` | object | P | 0.52.0 | [code] {owner_object_id, missing_role, missing_object_id} |
| `unreferenced_remnants[].missing_object_id` | string | P | 0.52.0 | [code] the missing object |
| `unreferenced_remnants[].missing_role` | string | P | 0.52.0 | [code] the role of the missing object |
| `unreferenced_remnants[].owner_object_id` | string | P | 0.52.0 | [code] the object that names the missing one |

## `refusal-v1`

**Command:** every command with a JSON form, when it refuses. **Exit codes:** 1 (always; the prose is on stderr beside it). **Since:** 0.54.0. See "Refusals" above. One document is written to stdout, and the text on stderr and the exit code are those of the text form. The fields are written in this order: `schema_version`, `command`, `refusal`, `reason`, `message`, `details`. A usage error (exit 2) prints no document.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `command` | string | P | 0.54.0 | the command, with its subcommand where it has one (`bundle-import`, `trust-maintainer-add`, `sync-pending`) |
| `details` | object | N | 0.60.0 | `null` unless the id defines an object; see "`details`, per id" |
| `details.candidates` | array | A | 0.60.0 | [code] here; held by `step3f_claim_chain_report`. A: `claim-chain-shared-block`: `[{claim_id, signature: {outcome, key_id}}]` |
| `details.claim_id` | string | A | 0.60.0 | A: `claim-not-found`, `not-a-claim`, `claim-has-several-parents`, `claim-parent-not-sealed`, `claim-signature-invalid`, `claim-does-not-fold` |
| `details.claim_ids` | array | A | 0.60.0 | [code] here; held by `step3f_claim_chain_report`. A: `claim-chain-cycle`: the loop in walk order, the closing claim named twice |
| `details.claim_parent_block_id` | string | A | 0.60.0 | [code] here; held by `j1b_details_and_the_store`. A: `claim-parent-not-sealed` |
| `details.command` | string | A | 0.72.0 | [code] A: `unaccept-incomplete`: the whole command that takes back every patch named and needed; it works as printed |
| `details.holder_pid` | integer | A | 0.60.0 | [code] here; held by `j1b_details_and_the_store`. A: `lock-conflict`, only when the lock judge read a pid |
| `details.max_bytes` | integer | A | 0.60.0 | A: `over-max-bytes` |
| `details.missing` | array | A | 0.72.0 | [code] A: `unaccept-incomplete`: the patches that are needed besides the ones named |
| `details.missing[]` | object | P | 0.72.0 | [code] {patch_id, why, claim_id} |
| `details.missing[].claim_id` | string | P | 0.72.0 | [code] the claim that makes the patch needed |
| `details.missing[].patch_id` | string | P | 0.72.0 | [code] the patch that is needed |
| `details.missing[].why` | string | P | 0.72.0 | [code] open: same-claim, another-claim, builds-on |
| `details.named` | array | A | 0.72.0 | [code] A: `unaccept-incomplete`: the patch ids given |
| `details.named[]` | string | P | 0.72.0 | [code] a patch id |
| `details.patch_ids` | array | A | 0.72.0 | [code] A: `unaccept-not-accepted`: the ids given that are no accepted, unsealed patch here |
| `details.patch_ids[]` | string | P | 0.72.0 | [code] a patch id |
| `details.patches` | array | A | 0.72.0 | [code] A: `unaccept-sealed`: each sealed patch given |
| `details.patches[]` | object | P | 0.72.0 | [code] {patch_id, branches} |
| `details.patches[].branches` | array | P | 0.72.0 | [code] the local branches whose history holds the patch; empty where none does |
| `details.patches[].branches[]` | string | P | 0.72.0 | [code] a branch ref name |
| `details.patches[].patch_id` | string | P | 0.72.0 | [code] the sealed patch |
| `details.ref_name` | string | A | 0.60.0 | [code] here; held by `j1b_details_and_the_store`. A: `interrupted-publication`, only when the state names a ref |
| `details.size` | integer | A | 0.60.0 | A: `over-max-bytes` of `cat` |
| `details.target_block_id` | string | A | 0.60.0 | [code] here; held by `step3f_claim_chain_report`. A: `claim-chain-shared-block` |
| `details.total_bytes` | integer | A | 0.60.0 | A: `over-max-bytes` of `extract` |
| `message` | string | P | 0.54.0 | the text stderr carries without `error: `; prose, not promised |
| `reason` | string | N | 0.54.0 | `null` except `no-checkpoint-in-reach`: `signer-not-adopted`, `not-recorded`, `no-checkpoint` |
| `refusal` | string | P | 0.54.0 | the id; open (see the list of ids) |
| `schema_version` | string | P | 0.54.0 | closed: refusal-v1 |

## `show-report-v1`

**Command:** `prikk show <id> --format json`. **Exit codes:** 0. **Since:** 0.36.0. The patches of a block, or one patch, with their operations and content.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `patches` | array | P | 0.36.0 |  |
| `patches[]` | object | P | 0.36.0 |  |
| `patches[].author` | object | N | 0.60.0 | **the AUTHOR key id the patch's signature names, and what this repository can say about it** (RFC 172 §2): `null` when the patch carries no AUTHOR signature. **`sound` means the signature verifies against the key material recorded for that id, and for a patch that arrived in a delivery that material came with it, so it is not a verified identity** (an author key is continuity, never a trust decision); `unverifiable` is the ordinary state of a patch whose key this repository holds no material for, and says nothing against it; `invalid` is an alarm; `unreadable` is not one about the patch: the recorded keys cannot be read, so the signature was not checked (`prikk verify` names the damage). With several AUTHOR signatures the object is about the one that failed |
| `patches[].author.key_id` | string | P | 0.60.0 | the AUTHOR key id the signature names |
| `patches[].author.outcome` | string | P | 0.60.0 | open: sound, unverifiable, invalid, unreadable, retired |
| `patches[].author.public_key` | string | N | 0.70.0 | the key recorded for the id, 64 hex digits; `null` where [the table above](#the-author-key-a-patch-names) says so |
| `patches[].operations` | array | P | 0.36.0 |  |
| `patches[].operations[]` | object | P | 0.36.0 |  |
| `patches[].operations[].content` | object | P | 0.36.0 |  |
| `patches[].operations[].content.author_key_id` | string | A | 0.38.0 | A: present exactly when `content.kind` is `rename-path` |
| `patches[].operations[].content.author_key_ids` | array | A | 0.45.0 | A: present exactly when `content.kind` is `rename-path` |
| `patches[].operations[].content.author_key_ids[]` | string | P | 0.45.0 |  |
| `patches[].operations[].content.content` | object | A | 0.36.0 | A: present exactly when `content.kind` is `create-file`; a blob content object |
| `patches[].operations[].content.content.blob_id` | string | A | 0.36.0 | A: present exactly when `kind` is `binary` or `unavailable` |
| `patches[].operations[].content.content.kind` | string | P | 0.36.0 | closed: text, binary, unavailable |
| `patches[].operations[].content.content.size` | integer | A | 0.36.0 | A: present exactly when `kind` is `binary` |
| `patches[].operations[].content.content.text` | string | A | 0.36.0 | A: present exactly when `kind` is `text` |
| `patches[].operations[].content.kind` | string | P | 0.36.0 | closed: create-file, edit-text, delete-node, replace-binary, rename-path, change-perm, create-symlink; **the keys below depend on it** |
| `patches[].operations[].content.mode` | integer | A | 0.36.0 | A: present exactly when `content.kind` is `create-file` |
| `patches[].operations[].content.new` | object | A | 0.36.0 | A: present exactly when `content.kind` is `replace-binary`; a blob content object |
| `patches[].operations[].content.new.blob_id` | string | A | 0.36.0 | A: present exactly when `kind` is `binary` or `unavailable` |
| `patches[].operations[].content.new.kind` | string | P | 0.36.0 | closed: text, binary, unavailable |
| `patches[].operations[].content.new.size` | integer | A | 0.36.0 | A: present exactly when `kind` is `binary` |
| `patches[].operations[].content.new.text` | string | A | 0.36.0 | [code] A: present exactly when `kind` is `text` |
| `patches[].operations[].content.new_mode` | integer | A | 0.36.0 | A: present exactly when `content.kind` is `change-perm` |
| `patches[].operations[].content.old` | object | A | 0.36.0 | A: present exactly when `content.kind` is `replace-binary`; a blob content object |
| `patches[].operations[].content.old.blob_id` | string | A | 0.36.0 | A: present exactly when `kind` is `binary` or `unavailable` |
| `patches[].operations[].content.old.kind` | string | P | 0.36.0 | closed: text, binary, unavailable |
| `patches[].operations[].content.old.size` | integer | A | 0.36.0 | A: present exactly when `kind` is `binary` |
| `patches[].operations[].content.old.text` | string | A | 0.36.0 | [code] A: present exactly when `kind` is `text` |
| `patches[].operations[].content.old_mode` | integer | A | 0.36.0 | A: present exactly when `content.kind` is `change-perm` |
| `patches[].operations[].content.old_span_text` | string | A | 0.36.0 | A: present exactly when `content.kind` is `edit-text` |
| `patches[].operations[].content.preimage` | object | A | 0.36.0 | A: present exactly when `content.kind` is `delete-node`: `{kind: "file", content}` or `{kind: "symlink", old_target}` |
| `patches[].operations[].content.preimage.content` | object | P | 0.36.0 |  |
| `patches[].operations[].content.preimage.content.blob_id` | string | A | 0.36.0 | [code] A: present exactly when `kind` is `binary` or `unavailable` |
| `patches[].operations[].content.preimage.content.kind` | string | P | 0.36.0 | closed: text, binary, unavailable |
| `patches[].operations[].content.preimage.content.size` | integer | A | 0.36.0 | [code] A: present exactly when `kind` is `binary` |
| `patches[].operations[].content.preimage.content.text` | string | A | 0.36.0 | A: present exactly when `kind` is `text` |
| `patches[].operations[].content.preimage.kind` | string | P | 0.36.0 | closed: file, symlink; a content union's kind |
| `patches[].operations[].content.preimage.old_target` | string | A | 0.36.0 | [code] A: present exactly when `preimage.kind` is `symlink` |
| `patches[].operations[].content.replacement_text` | string | A | 0.36.0 | A: present exactly when `content.kind` is `edit-text` |
| `patches[].operations[].content.target` | string | A | 0.36.0 | [code] A: present exactly when `content.kind` is `create-symlink` |
| `patches[].operations[].kind` | string | P | 0.36.0 | open: create-file, edit-text, delete-node, replace-binary, rename-path, change-perm, create-symlink |
| `patches[].operations[].paths` | array | P | 0.36.0 |  |
| `patches[].operations[].paths[]` | object | P | 0.36.0 |  |
| `patches[].operations[].paths[].path` | string | A | 0.36.0 | A: **a path is `{path}` or `{unresolved_node_id, reason}`**: `path` is present exactly when the node resolved; otherwise `unresolved_node_id` and `reason` are |
| `patches[].operations[].paths[].reason` | string | A | 0.41.0 | [code] A: present exactly with `unresolved_node_id`; it may be `null` there, when no reason is known |
| `patches[].operations[].paths[].unresolved_node_id` | string | A | 0.36.0 | [code] A: present exactly when `path` is absent |
| `patches[].patch_id` | string | P | 0.36.0 |  |
| `patches[].queued` | boolean | P | 0.42.0 |  |
| `patches[].acceptance_note` | string | N | 0.72.0 | open: taken-back, not-known. `taken-back`: every claim that named the patch was taken back (`prikk sync unaccept`, format 12), so the patch is held and no longer accepted here (its `state` reads `unclaimed`); `not-known`: the log of work taken back cannot be read, so it is not known whether the patch is still accepted (`show` goes on); `null` otherwise, and always below format 12 |
| `patches[].resolved_through_claim_id` | string | N | 0.56.0 | `null` unless a pending patch's path resolved through a claim |
| `patches[].state` | string | P | 0.56.0 | open: queued, pending, sealed, unclaimed |
| `recognized_by` | array | P | 0.60.0 | **who first sealed the block** (RFC 172 E), as `log`'s `blocks[].recognized_by[]`: one item per held claim that recognizes the block; **`[]` when none does and for a patch id**; always written |
| `recognized_by[]` | object | P | 0.60.0 | [code] here; held by `j2d_recognized_by`: `{claim_id, signature: {outcome, key_id}}` |
| `recognized_by[].claim_id` | string | P | 0.60.0 | [code] here; held by `j2d_recognized_by` |
| `recognized_by[].signature` | object | P | 0.60.0 | [code] here; held by `j2d_recognized_by` |
| `recognized_by[].signature.key_id` | string | N | 0.60.0 | [code] here; held by `j2d_recognized_by`. `null` for a claim that carries no MAINTAINER signature |
| `recognized_by[].signature.outcome` | string | P | 0.60.0 | [code] here; held by `j2d_recognized_by`. open: sound, unverifiable, invalid |
| `schema_version` | string | P | 0.36.0 | closed: show-report-v1 |

## `status-report-v1`

**Command:** `prikk status --format json`. **Exit codes:** 0. **Since:** 0.35.0. The repository, the active write-ahead log and the queue of commits not yet sealed.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `active_wal_records` | integer | P | 0.35.0 |  |
| `current_branch` | string | N | 0.42.0 | the branch `.prikk/current-branch` names, **open or closed** (0.66.0; `null` on a closed one before). `null` means one thing: the pointer names a branch that does not exist, or cannot be read. On a closed branch no command defaults to it, and a writer given it as `--ref` refuses (exit `1`) with the closed-branch sentence, as a plain `commit` does (`seal` with nothing queued says there is nothing to seal instead); `branch-closed` is that refusal's id, which no writer prints yet (none has a `--format json` form) |
| `heads_main_ref_state` | string | N | 0.35.0 | the id of `heads/main`'s current ref state, `null` when `heads/main` has none |
| `interrupted_materialization` | object | N | 0.43.0 | `null` unless a checkout or switch stopped part-way: `{routes: [string]}`, the commands that finish it. Since 0.63.0 it holds the one command the marker names (since 0.64.0, `prikk checkout --patch-materialize-delete --ref <ref>` for a stopped run of that form); two on the current branch only where the marker names no target (the switch alone where that branch has no published history) |
| `interrupted_materialization.routes` | array | P | 0.43.0 | [code] one command, as text; two only where the marker names no target and the current branch is published |
| `interrupted_materialization.routes[]` | string | P | 0.43.0 | [code] a command line that finishes the interrupted checkout or switch |
| `provisional_worktree` | object | N | 0.43.0 | `null` unless the worktree is not replay-verified: `{ref, block_id, replay_verified}` |
| `provisional_worktree.block_id` | string | P | 0.43.0 | [code] its block |
| `provisional_worktree.ref` | string | P | 0.43.0 | [code] the ref the worktree was provisionally materialized for |
| `provisional_worktree.replay_verified` | boolean | P | 0.43.0 | [code] always `false` |
| `queue` | object | P | 0.35.0 |  |
| `queue.already_sealed` | object | N | 0.58.0 | `null` unless a `seal` published and stopped before it cleaned the queue: `{block_id, route}` |
| `queue.already_sealed.block_id` | string | P | 0.58.0 | [code] the block the stopped `seal` published |
| `queue.already_sealed.route` | string | P | 0.58.0 | [code] the command that finishes it: `prikk seal --allow-no-audit` |
| `queue.count` | integer | P | 0.35.0 |  |
| `queue.hard_limit` | integer | N | 0.35.0 | `null` when nothing is queued |
| `queue.patches` | array | P | 0.35.0 |  |
| `queue.patches[]` | object | P | 0.35.0 |  |
| `queue.patches[].author` | object | N | 0.60.0 | **the AUTHOR key id the patch's signature names, and what this repository can say about it** (RFC 172 §2): `null` when the patch carries no AUTHOR signature. **`sound` means the signature verifies against the key material recorded for that id, and for a patch that arrived in a delivery that material came with it, so it is not a verified identity** (an author key is continuity, never a trust decision); `unverifiable` is the ordinary state of a patch whose key this repository holds no material for, and says nothing against it; `invalid` is an alarm; `unreadable` is not one about the patch: the recorded keys cannot be read, so the signature was not checked (`prikk verify` names the damage). With several AUTHOR signatures the object is about the one that failed |
| `queue.patches[].author.key_id` | string | P | 0.60.0 | the AUTHOR key id the signature names |
| `queue.patches[].author.outcome` | string | P | 0.60.0 | open: sound, unverifiable, invalid, unreadable, retired |
| `queue.patches[].author.public_key` | string | N | 0.70.0 | the key recorded for the id, 64 hex digits; `null` where [the table above](#the-author-key-a-patch-names) says so |
| `queue.patches[].message` | string | N | 0.35.0 | `null` when the patch carries no message |
| `queue.patches[].operations` | array | P | 0.35.0 |  |
| `queue.patches[].operations[]` | object | P | 0.35.0 |  |
| `queue.patches[].operations[].author_key_id` | string | A | 0.38.0 | [code] A: present exactly when `kind` is `rename-path`: the AUTHOR key id that asserted the rename (as `show`'s `content.author_key_id`) |
| `queue.patches[].operations[].kind` | string | P | 0.35.0 | open: create-file, edit-text, delete-node, rename-path, change-perm, replace-binary; `rename-path` is a shipped spelling. `create-symlink`, which `show` lists, is not here: `commit` refuses a symlink, so a queue holds none |
| `queue.patches[].operations[].paths` | array | P | 0.35.0 |  |
| `queue.patches[].operations[].paths[]` | object | P | 0.35.0 |  |
| `queue.patches[].operations[].paths[].path` | string | A | 0.35.0 | A: **a path is `{path}` or `{unresolved_node_id, reason}`**: `path` is present exactly when the node resolved; otherwise `unresolved_node_id` and `reason` are |
| `queue.patches[].operations[].paths[].unresolved_node_id` | string | A | 0.35.0 | A: present exactly when `path` is absent; **`status` gives no `reason` here, unlike `show`** |
| `queue.patches[].patch_id` | string | P | 0.35.0 |  |
| `queue.target_ref` | string | N | 0.35.0 | the ref the queued commits belong to; `null` when nothing is queued or the metadata is missing or malformed |
| `queue.target_ref_status` | string | N | 0.35.0 | closed: missing-metadata, malformed-metadata; `null` otherwise |
| `queue.threshold_status` | string | N | 0.35.0 | closed: none, warn, hard-limit; `null` when nothing is queued |
| `queue.warn_threshold` | integer | N | 0.35.0 | `null` when nothing is queued |
| `repository` | string | P | 0.35.0 | the repository directory (`.prikk`) as the operating system names it |
| `schema_version` | string | P | 0.35.0 | closed: status-report-v1 |
| `trailing_partial_wal_bytes` | integer | P | 0.35.0 |  |

## `sync-accept-v1`

**Command:** `prikk sync accept <file> --format json`. **Exit codes:** 0. **Since:** 0.60.0. What a delivery of patches, blobs, claims and tags did to this repository, and how each signature it carried checked out. **A refusal is `refusal-v1` and carries no count**: whether the store changed is that refusal id's own row ([the store did not change](#the-store-did-not-change)); `lock-conflict` has it for `sync accept`, held by `sync_accept_meeting_a_held_lock_changes_nothing`.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `accepted_again_claims` | array | P | 0.72.0 | **the claims `prikk sync unaccept` had taken back that this accept brought back** (format 12): an *accepted* record was written after the objects, **also when no object was new** (`written_object_count` is then `0`); ids in claim-id order, `[]` otherwise |
| `accepted_again_claims[]` | string | P | 0.72.0 | a claim id |
| `author_signatures` | array | P | 0.60.0 | one item per carried patch that has an AUTHOR signature (a patch with none is absent): `sound` when key material recorded for the key id verifies it, `unverifiable` when none was ever recorded. **Not a trust decision** |
| `author_signatures[]` | object | P | 0.60.0 |  |
| `author_signatures[].patch_id` | string | P | 0.60.0 |  |
| `author_signatures[].signature` | object | P | 0.60.0 |  |
| `author_signatures[].signature.key_id` | string | P | 0.60.0 | the AUTHOR key id the signature names |
| `author_signatures[].signature.outcome` | string | P | 0.60.0 | open: sound, unverifiable, retired (0.72.0: the key was retired in this repository; see [the table above](#the-author-key-a-patch-names)) |
| `author_signatures[].signature.public_key` | string | N | 0.70.0 | the key recorded for the id, which the signature verified against; `null` for `unverifiable`: none is recorded ([the table above](#the-author-key-a-patch-names)) |
| `blob_count` | integer | P | 0.60.0 | blobs the artifact carried |
| `claim_count` | integer | P | 0.60.0 | recognition claims the artifact carried |
| `claim_signatures` | array | P | 0.60.0 | one item per carried claim: its MAINTAINER signature against this repository's adopted keys, `sync-pending-v1`'s signature object. **The ids are what `sync seal` takes** (`claims_file` lists the same ids) |
| `claim_signatures[]` | object | P | 0.60.0 |  |
| `claim_signatures[].claim_id` | string | P | 0.60.0 |  |
| `claim_signatures[].signature` | object | P | 0.60.0 |  |
| `claim_signatures[].signature.key_id` | string | P | 0.60.0 | the MAINTAINER key id the signature names |
| `claim_signatures[].signature.outcome` | string | P | 0.60.0 | open: sound, unverifiable; an accept refuses an `invalid` claim signature, so none is listed |
| `claims_file` | string | N | 0.60.0 | the path `--claims-out` named (as given), where the claim ids were written, one per line; `null` without `--claims-out` |
| `dropped_signatures` | array | P | 0.60.0 | signatures the artifact carried for an object already held here that were not stored; empty when none |
| `dropped_signatures[]` | object | P | 0.60.0 | [code] here; held by `j3a_sync_accept_json`: `{object_type, object_id, signer_role, key_id, reason}` |
| `dropped_signatures[].key_id` | string | P | 0.60.0 | [code] here; held by `j3a_sync_accept_json` |
| `dropped_signatures[].object_id` | string | P | 0.60.0 | [code] here; held by `j3a_sync_accept_json` |
| `dropped_signatures[].object_type` | string | P | 0.60.0 | [code] here; held by `j3a_sync_accept_json` |
| `dropped_signatures[].reason` | string | P | 0.60.0 | [code] here; held by `j3a_sync_accept_json`. Prose, not promised |
| `dropped_signatures[].signer_role` | string | P | 0.60.0 | [code] here; held by `j3a_sync_accept_json`. open: author, maintainer, ci, audit |
| `merged_object_count` | integer | P | 0.60.0 | **objects the repository already held, to which the artifact added a signature.** No new object was written for them; the held object gained a signature. The text says *objects gaining signatures* |
| `patch_count` | integer | P | 0.60.0 | patches the artifact carried |
| `recorded_author_key_count` | integer | P | 0.60.0 | AUTHOR key entries the artifact carried and this run recorded (continuity only, not a trust decision); `0` on a delivery accepted before |
| `schema_version` | string | P | 0.60.0 | closed: sync-accept-v1 |
| `tag_count` | integer | P | 0.60.0 | tags the artifact carried |
| `tag_signatures` | array | P | 0.60.0 | one item per carried tag: its MAINTAINER signature, reported and never gating |
| `tag_signatures[]` | object | P | 0.60.0 |  |
| `tag_signatures[].signature` | object | P | 0.60.0 |  |
| `tag_signatures[].signature.key_id` | string | P | 0.60.0 | the MAINTAINER key id the signature names |
| `tag_signatures[].signature.outcome` | string | P | 0.60.0 | open: sound, unverifiable |
| `tag_signatures[].tag_id` | string | P | 0.60.0 |  |
| `written_object_count` | integer | P | 0.60.0 | **objects this run wrote that the repository did not hold before.** A delivery that was accepted before writes none (`0`) |

## `sync-pending-v1`

**Command:** `prikk sync pending --format json`. **Exit codes:** 0. **Since:** 0.56.0. The patches a `sync accept` left that no block holds yet, and the claims that recognize them.

**`"invalid"` is the one `signature.outcome` a tool consuming this listing must treat as an alarm:** a detected forgery under a key this repository has adopted, a MAINTAINER signature whose algorithm is not Ed25519, or no MAINTAINER signature at all, carried alongside `"reason"` (the refusal's own text) and, for the first two cases, `"key_id"`; the last case's `"key_id"` is `null`, since there is no signature to name one from. It is reported for that one claim only, beside every other pending patch: it never refuses the whole listing, unlike `sync accept` and `sync seal`, which still refuse outright on the identical signature check. `target_block_id` is the block the claim recognizes, the same field and meaning as [`extract-report-v1`](#extract-report-v1)'s `target_block_id`. `parent_block_ids` is the block(s) the claim declares as `target_block_id`'s own parents, the same meaning as `extract-report-v1`'s `claim_parent_block_id`, but as a **list**: `[]` for a root claim, one entry ordinarily, two for a claim about a merge. The listing reports a merge-shaped claim in full rather than refusing one, unlike `extract --claim`, which has no mainline to pick from and refuses such a claim outright. **`claims` is never empty:** the listing's membership requires a held claim, so every entry has at least one; a patch no held claim names is `unclaimed` (`show`'s own `state`), not pending, and is not in the listing. `patches[]` is ordered by patch id, the order the text form uses; each entry's `claims[]` is ordered by claim id.

```json
{"schema_version": "sync-pending-v1", "patches": [{"patch_id": "<id>", "author": {"outcome": "sound", "key_id": "<key-id>", "public_key": "<64-hex>"}, "claims": [{"claim_id": "<id>", "target_block_id": "<id>", "parent_block_ids": ["<id>"], "signature": {"outcome": "sound", "key_id": "<key-id>"}}, {"claim_id": "<id>", "target_block_id": "<id>", "parent_block_ids": [], "signature": {"outcome": "invalid", "key_id": "<key-id>", "reason": "<the refusal's own text>"}}]}]}
```

| path | type | presence | since | notes |
|---|---|---|---|---|
| `patches` | array | P | 0.56.0 |  |
| `patches[]` | object | P | 0.56.0 |  |
| `patches[].author` | object | N | 0.60.0 | **the AUTHOR key id the patch's signature names, and what this repository can say about it** (RFC 172 §2): `null` when the patch carries no AUTHOR signature. **`sound` means the signature verifies against the key material recorded for that id, and for a patch that arrived in a delivery that material came with it, so it is not a verified identity** (an author key is continuity, never a trust decision); `unverifiable` is the ordinary state of a patch whose key this repository holds no material for, and says nothing against it; `invalid` is an alarm; `unreadable` is not one about the patch: the recorded keys cannot be read, so the signature was not checked (`prikk verify` names the damage). With several AUTHOR signatures the object is about the one that failed |
| `patches[].author.key_id` | string | P | 0.60.0 | the AUTHOR key id the signature names |
| `patches[].author.outcome` | string | P | 0.60.0 | open: sound, unverifiable, invalid, unreadable, retired |
| `patches[].author.public_key` | string | N | 0.70.0 | the key recorded for the id, 64 hex digits; `null` where [the table above](#the-author-key-a-patch-names) says so |
| `patches[].claims` | array | P | 0.56.0 |  |
| `patches[].claims[]` | object | P | 0.56.0 |  |
| `patches[].claims[].claim_id` | string | P | 0.56.0 |  |
| `patches[].claims[].parent_block_ids` | array | P | 0.56.0 |  |
| `patches[].claims[].parent_block_ids[]` | string | P | 0.56.0 |  |
| `patches[].claims[].signature` | object | P | 0.56.0 |  |
| `patches[].claims[].signature.key_id` | string | N | 0.56.0 | `null` for an `invalid` signature that names no key |
| `patches[].claims[].signature.outcome` | string | P | 0.56.0 | open: sound, unverifiable, invalid |
| `patches[].claims[].signature.reason` | string | A | 0.56.0 | [code] A: present exactly when `outcome` is `invalid` |
| `patches[].claims[].target_block_id` | string | P | 0.56.0 |  |
| `patches[].patch_id` | string | P | 0.56.0 |  |
| `schema_version` | string | P | 0.56.0 | closed: sync-pending-v1 |
| `taken_back_patches` | array | P | 0.72.0 | the patches `prikk sync unaccept` took back (format 12): held, named by no claim that still counts and by no block, in patch-id order; `[]` where none, and always below format 12. They are **not** in `patches` |
| `taken_back_patches[]` | string | P | 0.72.0 |  |

## `sync-unaccept-v1`

**Command:** `prikk sync unaccept <patch-id>... --format json`. **Exit codes:** 0 (also when every id given was taken back already: `taken_back` is `0`); a refusal is `refusal-v1` (`unaccept-incomplete`, `unaccept-sealed`, `unaccept-not-accepted`, and the ids every command shares). **Since:** 0.72.0 (repository format 12). What was taken back: **exactly the patches named, or nothing.** The patches, the blobs and the claims stay on this disk, `prikk verify` calls them unreached, and an archive made before still holds them; the work comes back only by `prikk sync accept` of its artifact again.

```json
{"schema_version": "sync-unaccept-v1", "taken_back": 2, "already_taken_back": 0, "patch_ids": ["<id>", "<id>"], "claim_ids": ["<id>", "<id>"], "already_taken_back_patch_ids": []}
```

| path | type | presence | since | notes |
|---|---|---|---|---|
| `already_taken_back` | integer | P | 0.72.0 | the ids given that were taken back before; they counted as named |
| `already_taken_back_patch_ids` | array | P | 0.72.0 | those ids, in patch-id order |
| `already_taken_back_patch_ids[]` | string | P | 0.72.0 | |
| `claim_ids` | array | P | 0.72.0 | the claims taken back by this command, in claim-id order |
| `claim_ids[]` | string | P | 0.72.0 | |
| `patch_ids` | array | P | 0.72.0 | the patches taken back by this command, in patch-id order |
| `patch_ids[]` | string | P | 0.72.0 | |
| `schema_version` | string | P | 0.72.0 | closed: sync-unaccept-v1 |
| `taken_back` | integer | P | 0.72.0 | the number of patches taken back by this command; `0` when every id given was taken back already |

## `tag-list-v1`

**Command:** `prikk tag [list] --format json`. **Exit codes:** 0. **Since:** 0.39.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `schema_version` | string | P | 0.39.0 | closed: tag-list-v1 |
| `tags` | array | P | 0.39.0 |  |
| `tags[]` | object | P | 0.39.0 |  |
| `tags[].ref_name` | string | P | 0.39.0 |  |
| `tags[].target_block_id` | string | P | 0.39.0 |  |

## `tree-listing-v1`

**Command:** `prikk tree --format json`. **Exit codes:** 0. **Since:** 0.46.0. The files at a point.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `entries` | array | P | 0.46.0 |  |
| `entries[]` | object | P | 0.46.0 |  |
| `entries[].content_id` | string | A | 0.46.0 | A: present exactly when `encoding` is `binary` |
| `entries[].encoding` | string | P | 0.46.0 | open: text, binary |
| `entries[].kind` | string | P | 0.46.0 | open: file |
| `entries[].mode` | integer | P | 0.46.0 |  |
| `entries[].path` | string | P | 0.46.0 |  |
| `entries[].size` | integer | P | 0.46.0 |  |
| `point` | string | P | 0.46.0 |  |
| `prefix` | string | N | 0.46.0 | `--prefix` as given, or `null`; **a prefix that matches nothing is an empty `entries`, exit 0, not a refusal** |
| `schema_version` | string | P | 0.46.0 | closed: tree-listing-v1 |
| `target_block_id` | string | N | 0.46.0 | `null` for a branch never published |

## `trust-add-v1`

**Command:** `prikk trust maintainer add --format json`. **Exit codes:** 0. **Since:** 0.56.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `adopted_count` | integer | P | 0.56.0 |  |
| `key_id` | string | P | 0.56.0 |  |
| `newly_added` | boolean | P | 0.56.0 |  |
| `public_key` | string | P | 0.56.0 |  |
| `schema_version` | string | P | 0.56.0 | closed: trust-add-v1 |

## `trust-apply-v1`

**Command:** `prikk trust apply <file> --format json`. **Exit codes:** 0 applied, or a repeat that found the statement's record already the last. **Since:** 0.61.0. A statement a maintainer signed beforehand with `prikk trust statement`, appended after its checks: **nothing is written before any of them**, and `apply` reads no seed.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `action` | string | P | 0.61.0 | closed: add, remove, retire, rotate, move-earlier; `move-earlier` (0.69.0) is made by `prikk trust maintainer retire --key-id <id> --at <ref>=<block>` or by a statement made with `prikk trust statement move-earlier`, and needs format 11 or 12 |
| `adopted_after` | array | P | 0.61.0 | the adopted key ids now |
| `adopted_after[]` | string | P | 0.61.0 | a key id |
| `adopted_before` | array | P | 0.61.0 | the adopted key ids at the tip the statement names, in adoption order |
| `adopted_before[]` | string | P | 0.61.0 | a key id |
| `applied` | boolean | P | 0.61.0 | `true`: a record was appended. `false`: the statement's record was already the last one (a repeat after a kill); nothing was written |
| `in_history` | string | P | 0.61.0 | the block the statement names (`--in-history`), 64 hex digits |
| `key_id` | string | P | 0.61.0 | the key the action is about (a rotation's `from`) |
| `schema_version` | string | P | 0.61.0 | closed: trust-apply-v1 |
| `seq` | integer | P | 0.61.0 | the record's place in the chain |
| `signed_by` | string | P | 0.61.0 | the maintainer who signed the statement |
| `to` | string | N | 0.61.0 | a rotation's new key id; `null` for every other action |
| `transitions_before` | integer | P | 0.61.0 | how many transitions were under the trust tip the statement names |
| `trust_tip_after` | string | P | 0.61.0 | the trust tip after the record (equal to `trust_tip_before` for a repeat) |
| `trust_tip_before` | string | P | 0.61.0 | the trust tip the statement names, 64 hex digits |

## `trust-author-list-v1`

**Command:** `prikk trust author list --format json`. **Exit codes:** 0 (an empty list too, in every repository format); 1 where the author-key container has a damaged entry (a refusal, `refusal-v1`: **the same refusal a patch's `unreadable` author names**; a trailing partial tail is not refused, the entries before it are whole). **Since:** 0.70.0. Every author key id this repository has recorded, with its public key(s): **recorded on first sight, bound to the id for this repository, and conferring no authority.** It adopts nothing and writes nothing. Compare a key with `prikk key public --role author` on the author's machine.

**One entry per key id:** the ids are unique, in key id order. `public_keys` is an array so that no reader loses a key by keying the list by id: it holds one key, and **two only in a legacy state** (one id bound to two keys, which `verify` fails on once a patch under that id is sealed; [Trust and Threat Model](trust-threat-model.md) says how an id binds to one key); the keys are sorted, and the same key recorded twice is one entry.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `keys` | array | P | 0.70.0 | empty when no author key is recorded |
| `keys[]` | object | P | 0.70.0 |  |
| `keys[].key_id` | string | P | 0.70.0 | the AUTHOR key id; unique in the list |
| `keys[].public_keys` | array | P | 0.70.0 | the public keys recorded for the id, sorted; never empty; two only in the legacy state above |
| `keys[].public_keys[]` | string | P | 0.70.0 | 64 hex digits |
| `keys[].retired` | boolean | P | 0.72.0 | whether this repository retired the key, by an id of it or by the key itself (`prikk trust author retire`, format 12); `false` in every other repository format |
| `schema_version` | string | P | 0.70.0 | closed: trust-author-list-v1 |

## `trust-check-v1`

**Command:** `prikk trust maintainer check --key-id <id> --format json`. **Exit codes:** 0 trusted; 1 not trusted (the report). **Since:** 0.34.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `key_id` | string | P | 0.34.0 |  |
| `public_key` | string | N | 0.34.0 | `null` when the id is not adopted |
| `schema_version` | string | P | 0.34.0 | closed: trust-check-v1 |
| `trusted` | boolean | P | 0.34.0 |  |

## `trust-import-v1`

**Command:** `prikk trust import <file> --format json`. **Exit codes:** 0 imported, or a repeat that found exactly this record already held. **Since:** 0.61.0. The trust record `prikk trust export` wrote, given to a repository that has none (made by `init`, before any `trust maintainer add`): **every check comes before the first write**, and the import reads no seed. A repeat after a kill completes a prefix of exactly this record.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `adopted` | array | P | 0.61.0 | the adopted ids now, in adoption order |
| `adopted[]` | string | P | 0.61.0 | a key id |
| `imported` | boolean | P | 0.61.0 | `true`: something was written. `false`: the repository already held exactly this record; nothing was written |
| `keys` | array | P | 0.61.0 | every key the record binds, with where it stands: the root epoch's, then the ids the chain's adds bound |
| `keys[]` | object | P | 0.61.0 | `{key_id, public_key, state}` |
| `keys[].key_id` | string | P | 0.61.0 | the bound id |
| `keys[].public_key` | string | P | 0.61.0 | its public key, 64 hex digits |
| `keys[].state` | string | P | 0.61.0 | closed: adopted, removed, retired |
| `resumed` | boolean | P | 0.61.0 | `true` when an interrupted import of this file (its journal) was found and this run completed it |
| `schema_version` | string | P | 0.61.0 | closed: trust-import-v1 |
| `transitions` | integer | P | 0.61.0 | how many transitions the chain holds |
| `trust_tip` | string | P | 0.61.0 | the trust tip, 64 hex digits: **the source's** |

## `trust-list-v1`

**Command:** `prikk trust maintainer list --format json`. **Exit codes:** 0. **Since:** 0.34.0.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `chain` | array | P | 0.61.0 | the chain's records, oldest first; **empty when there is none**, and always in a format-6, 7 or 8 repository (they record trust changes as snapshots and have no chain) |
| `chain[]` | object | P | 0.61.0 |  |
| `chain[].action` | string | P | 0.61.0 | closed: add, remove, retire, rotate, move-earlier, retire-author; every one-step verb writes its record unsigned (`trust maintainer add`, `remove`, `retire`, `rotate`, `retire --at` of a key already retired for `move-earlier`, and `trust author retire`), and a signed record comes only from `trust statement` and `trust apply`, which have no form for `retire-author`. `move-earlier` (0.69.0, format 11 and later) is the record that moves a retired key's point earlier; `retire-author` (0.72.0, format 12 only) retires an AUTHOR key (`chain[].key_id` is that AUTHOR key's id, `chain[].public_key` the key that is retired, `chain[].point` the refs it was retired at) |
| `chain[].key_id` | string | P | 0.61.0 | the key the action is about (a `rotate`'s `from`) |
| `chain[].point` | array | N | 0.61.0 | a `retire`'s, `rotate`'s, `move-earlier`'s or `retire-author`'s snapshot of ref tips, each `{ref, tip_block, tip_ref_state}` (`tip_ref_state` is `null` for `--at <ref>=<block>`); `null` for an `add` and a `remove` |
| `chain[].point[]` | object | P | 0.61.0 | [code] one ref's tip |
| `chain[].point[].ref` | string | P | 0.61.0 | [code] the ref |
| `chain[].point[].tip_block` | string | P | 0.61.0 | [code] its tip block, 64 hex digits |
| `chain[].point[].tip_ref_state` | string | N | 0.61.0 | [code] its RefState, 64 hex digits; `null` for a point given as `--at <ref>=<block>` |
| `chain[].public_key` | string | N | 0.61.0 | the public key an `add` or a `rotate` adopts, or a `retire-author` retires (64 hex digits); `null` for a `remove` and a `retire` |
| `chain[].reason` | string | N | 0.61.0 | a `retire`'s reason, as the maintainer wrote it (1 to 1,024 bytes of UTF-8, no control character); `null` when none was given, and for every other action |
| `chain[].seq` | integer | P | 0.61.0 | `1` for the first record, then `+1` |
| `chain[].signed_by` | string | N | 0.61.0 | **the signer's key id, or `null` for an unsigned record, which is what every one-step verb writes** (`trust maintainer add` and `remove` never sign) |
| `chain[].statement` | object | N | 0.61.0 | a signed record's statement `{trust_tip, in_history}`, both under its signature; `null` for an unsigned record |
| `chain[].statement.in_history` | string | N | 0.61.0 | the block the statement names, which a local ref held when it was applied; `verify` never re-checks it |
| `chain[].statement.trust_tip` | string | N | 0.61.0 | the trust tip the statement was made for (64 hex digits): the record's previous hash |
| `chain[].to` | string | N | 0.61.0 | a `rotate`'s new key id; `null` for every other action |
| `for_a_statement` | object | P | 0.61.0 | **what a statement is made from**, read here because this command reads no seed: `{trust_tip, in_history}` |
| `for_a_statement.in_history` | string | N | 0.61.0 | the tip block of the current branch (64 hex digits): the block a statement names, which a local ref's history must hold; **`null` when the repository has no block yet** (a statement cannot be made there), **when the current branch gives none** (0.63.0: it has no block yet or cannot be read, or `.prikk/current-branch` is empty, unusable or names a branch that does not exist; the text form says which), and in a format-6, 7 or 8 repository, where no statement can be applied. **A closed current branch gives its tip** (0.67.0; through 0.66.0 it was `null`) |
| `for_a_statement.trust_tip` | string | P | 0.61.0 | the same trust tip as `trust_tip` |
| `keys` | array | P | 0.34.0 |  |
| `keys[]` | object | P | 0.34.0 |  |
| `keys[].also_adopted_as` | array | P | 0.68.0 | the **other** key ids this row's public key is adopted as, in adoption order; `[]` for a key adopted under this id alone. A repository made by 0.67.0 or earlier can hold one key under two ids (a new one is refused: `maintainer-key-bound-to-another-id`); each of the two rows names the other. Rows and their order are as before |
| `keys[].defect` | string | N | 0.61.0 | open: id-looks-derived-but-is-not-the-keys, public-key-cannot-verify; **`null` for a binding with nothing to say** (every label, and every key that verifies). A binding `trust maintainer add` would now refuse (0.61.0): an id of the shape `ed25519-` and 16 hex digits that is not the key's own, or a public key that cannot verify anything. **Reading is unchanged**: what such a binding signed verifies as before |
| `keys[].defect_message` | string | N | 0.61.0 | `null` when `defect` is; otherwise what is wrong, in prikk's own words, never calling the repository damaged (prose, not promised in its wording) |
| `keys[].key_id` | string | P | 0.34.0 |  |
| `keys[].public_key` | string | P | 0.34.0 |  |
| `schema_version` | string | P | 0.34.0 | closed: trust-list-v1 |
| `trust_tip` | string | P | 0.61.0 | **the trust tip** (0.61.0, RFC 172 §3A): the SHA-256 of the last chain record, as 64 lowercase hex digits, or of the root epoch while there is no chain, so every repository has one. A statement is made for exactly one trust tip |

## `unlock-listing-v1`

**Command:** `prikk unlock --format json` (the listing only: `--lock`, `--yes` and `--force` with it are a usage error). **Exit codes:** 0. **Since:** 0.60.0. The lock files this repository holds, each with what is known about its holder. **`unlock --lock` is unchanged: it takes a path as the operating system reads it, so join a listed `path` with the repository's path** (the directory that holds `.prikk/`). **Liveness is advisory:** `does-not-appear-running` and `unknown` are not proof it is safe to clear a lock, and `appears-running` is a reason not to.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `locks` | array | P | 0.60.0 | empty when no lock is held; in the order the text lists them |
| `locks[]` | object | P | 0.60.0 |  |
| `locks[].kind` | string | P | 0.60.0 | closed: active, ref, container:ref-pointer-index, container:ref-log, container:received-index, container:trust-policy, container:object-store, other; `other` is a lock body whose kind this version does not name (a newer prikk's, or an incomplete one) |
| `locks[].liveness` | string | P | 0.60.0 | closed: appears-running, does-not-appear-running, unknown |
| `locks[].liveness_reason` | string | P | 0.60.0 | closed: same-process, process-gone, pid-reused, rebooted, older-prikk, incomplete-body, other-namespace, other-os, other-machine, machine-not-established, field-unreadable, could-not-check |
| `locks[].path` | string | P | 0.60.0 | **relative to the repository's root and starting with `.prikk/`** (for example `.prikk/refs/locks/<name>.lock`), spelled with `/` on every platform |
| `locks[].pid` | integer | N | 0.60.0 | the pid the holder recorded; `null` when the body is incomplete. **For a person to read, never to decide on:** it can name another process in another pid namespace |
| `locks[].start` | string | N | 0.60.0 | the holder's recorded start time, platform units, opaque beyond equality; `null` for an older prikk's body or an incomplete one |
| `schema_version` | string | P | 0.60.0 | closed: unlock-listing-v1 |

## `verify-report-v1`

**Command:** `prikk verify --format json`. **Exit codes:** 0 `verdict.ok`; 1 not ok (the report). **Since:** 0.25.0. The repository's verification.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `active_sessions` | object | P | 0.27.0 |  |
| `active_sessions.count` | integer | P | 0.27.0 |  |
| `active_sessions.verified_count` | integer | P | 0.27.0 |  |
| `block_seals` | array | P | 0.57.0 |  |
| `block_seals[]` | object | P | 0.57.0 |  |
| `block_seals[].block_id` | string | P | 0.57.0 |  |
| `block_seals[].sealed_by` | array | P | 0.57.0 |  |
| `block_seals[].sealed_by[]` | string | P | 0.57.0 |  |
| `block_seals[].sealed_by_signatures` | array | P | 0.57.0 |  |
| `block_seals[].sealed_by_signatures[]` | object | P | 0.57.0 |  |
| `block_seals[].sealed_by_signatures[].key_id` | string | P | 0.57.0 |  |
| `block_seals[].sealed_by_signatures[].outcome` | string | P | 0.57.0 | open: sound, unverifiable, invalid |
| `block_seals[].trusted_by` | string | N | 0.57.0 | the adopted key whose signature verified; `null` when none did |
| `closed_branch_set_aside` | array | P | 0.66.0 | **records only closed branches reach, signed by a key that does not count here (removed, or retired past its point): a note, never a failure, and never an item of `publication_trust_issues[]`.** A branch counts as closed here only when the RefState that closed it is signed by a key that counts. One that an open branch, a tag, a received ref or any other ref also reaches is a `publication_trust_issues[]` item and blocks, as before. Set aside, still readable. Empty when there is none. **A report whose only trust findings are here exits `0`** |
| `closed_branch_set_aside[]` | object | P | 0.66.0 | one item per record and signing key; no `repair` and no `argv` |
| `closed_branch_set_aside[].code` | string | P | 0.66.0 | open: PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE |
| `closed_branch_set_aside[].key_id` | string | P | 0.66.0 | the signing key that does not count |
| `closed_branch_set_aside[].message` | string | P | 0.66.0 | prose, not promised: *set aside, still readable*, with the `extract` line |
| `closed_branch_set_aside[].object_id` | string | P | 0.66.0 | the block, ref state or ref update |
| `closed_branch_set_aside[].object_type` | string | P | 0.66.0 | closed: block, ref-state, ref-update |
| `closed_branch_set_aside[].ref_name` | string | P | 0.66.0 | a closed branch that reaches it |
| `failed_objects` | array | P | 0.57.0 |  |
| `failed_objects[]` | object | P | 0.57.0 | [code] {object_type, object_id, locator, class, message} |
| `failed_objects[].class` | string | P | 0.57.0 | [code] open: corrupt, outside-version-rule, unclassified |
| `failed_objects[].locator` | string | P | 0.57.0 | [code] where the object is stored |
| `failed_objects[].message` | string | P | 0.57.0 | [code] prose, not promised |
| `failed_objects[].object_id` | string | N | 0.57.0 | [code] `null` when the id could not be read |
| `failed_objects[].object_type` | string | P | 0.57.0 | [code] the object type |
| `non_ascii_paths_in_old_format` | array | P | 0.57.0 |  |
| `non_ascii_paths_in_old_format[]` | object | P | 0.57.0 | [code] {patch_id, path, repository_format}: a warning, not a failure |
| `non_ascii_paths_in_old_format[].patch_id` | string | P | 0.57.0 | [code] the patch |
| `non_ascii_paths_in_old_format[].path` | string | P | 0.57.0 | [code] the path |
| `non_ascii_paths_in_old_format[].repository_format` | integer | P | 0.57.0 | [code] the repository format number |
| `object_items` | object | P | 0.57.0 |  |
| `object_items.failed` | integer | P | 0.57.0 |  |
| `object_items.scanned` | integer | P | 0.57.0 |  |
| `publication_trust_issues` | array | P | 0.57.0 |  |
| `publication_trust_issues[]` | object | P | 0.57.0 |  |
| `publication_trust_issues[].code` | string | P | 0.57.0 | open: PRIKK-TRUST-PUBLICATION-UNTRUSTED, PRIKK-TRUST-SIGNED-AFTER-RETIREMENT, PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD (0.71.0), PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE, PRIKK-TRUST-CHAIN-BROKEN, PRIKK-TRUST-TRANSITION-INVALID, PRIKK-TRUST-CHAIN-NEWER, PRIKK-TRUST-POLICY-INVALID; the first four say what a key signed (or, for the fourth, that it is not known here yet), the other four are about the chain or the policy itself |
| `publication_trust_issues[].key_id` | string | N | 0.57.0 | `null` when no key is named |
| `publication_trust_issues[].message` | string | P | 0.60.0 | prose, not promised; **every item of this array blocks**: `verdict.ok` is false while it holds one |
| `publication_trust_issues[].object_id` | string | N | 0.57.0 | `null` for an issue about no object |
| `publication_trust_issues[].object_type` | string | N | 0.57.0 | `null` for an issue about no object |
| `publication_trust_issues[].outcome` | string | N | 0.57.0 | `null` for an issue about no object |
| `not_replayed_notes` | array | P | 0.71.0 | **a Block that does not replay and that nothing local reaches** (its state root does not recompute, its checkpoint does not describe it, or a well-formed operation does not apply to the state under it; no local ref, tag, queued work or retirement point reaches it, **whether a `remotes/` ref reaches it or nothing does**): a note, not a failure, so it is not in `warning_counts` and the verdict is not failed by it. It is a note only when the reachability walk finished; when it did not, nothing is excused. The same object while something local reaches it is a failure. A wrong shape, a patch that does not decode, an object it needs that is not held or cannot be read, a changed checksum and a changed id are never notes |
| `not_replayed_notes[]` | object | P | 0.71.0 | [code] {object_id, object_type, reached_by, reason} |
| `not_replayed_notes[].object_id` | string | P | 0.71.0 | [code] the object that does not replay |
| `not_replayed_notes[].object_type` | string | P | 0.71.0 | [code] its type (`block`) |
| `not_replayed_notes[].reached_by` | string | P | 0.71.0 | [code] what reaches it: `received` (a `remotes/` ref does; `prikk received remove` takes the pointer) or `nothing` (no ref does: a plain import stopped before its pointer, or a ref that was removed) |
| `not_replayed_notes[].reason` | string | P | 0.71.0 | [code] prose, not promised: what the check said |
| `received_unadopted` | array | P | 0.60.0 | **received history signed by a key this repository has not adopted: information, never a failure, and never an item of `publication_trust_issues[]`.** An object reachable from `remotes/` refs alone, every MAINTAINER signature of which is by an unadopted key; one that any local ref (a branch or a tag) also reaches is a `publication_trust_issues[]` item and blocks, as before. Empty when there is none. **A report whose only trust findings are here exits `0`** |
| `received_unadopted[]` | object | P | 0.60.0 | one item per object and signing key; **no `repair` and no `argv`: adopting a key is a decision a person makes**, and the sentence names the line that does it |
| `received_unadopted[].code` | string | P | 0.60.0 | open: PRIKK-TRUST-RECEIVED-UNADOPTED |
| `received_unadopted[].key_id` | string | P | 0.60.0 | the signing key this repository has not adopted |
| `received_unadopted[].message` | string | P | 0.60.0 | prose, not promised: *received history signed by \<key\>, which this repository has not adopted, is not verified*, with the line that adopts the key |
| `received_unadopted[].object_id` | string | P | 0.60.0 | the block or ref state |
| `received_unadopted[].object_type` | string | P | 0.60.0 | closed: block, ref-state |
| `ref_publication_issues` | array | P | 0.60.0 | every ref-publication finding, blocking or not; empty when there is none |
| `ref_publication_issues[]` | object | P | 0.60.0 |  |
| `ref_publication_issues[].blocking` | boolean | P | 0.60.0 | true when it fails the verdict (`verdict.ok` is false). **A publication still in flight is `false`**: `verdict.ok` stays true and the exit code is 0 |
| `ref_publication_issues[].code` | string | P | 0.60.0 | open; a `PRIKK-VERIFY-REF-*` code |
| `ref_publication_issues[].message` | string | P | 0.60.0 | prose, not promised |
| `ref_publication_issues[].ref_name` | string | N | 0.60.0 | `null` when the finding is about no one ref |
| `schema_version` | string | P | 0.25.0 | closed: verify-report-v1 |
| `sealed_path_collisions` | array | P | 0.57.0 |  |
| `sealed_path_collisions[]` | object | P | 0.57.0 | [code] {block_id, first_path, second_path, blocks}: a warning, not a failure |
| `sealed_path_collisions[].block_id` | string | P | 0.57.0 | [code] the block |
| `sealed_path_collisions[].blocks` | integer | P | 0.57.0 | [code] how many blocks hold the collision |
| `sealed_path_collisions[].first_path` | string | P | 0.57.0 | [code] one of the two paths |
| `sealed_path_collisions[].second_path` | string | P | 0.57.0 | [code] the other |
| `stages` | array | P | 0.25.0 |  |
| `stages[]` | object | P | 0.25.0 |  |
| `stages[].after` | string | A | 0.25.0 | A: present exactly when `status` is `halted`: the stage after which the run stopped |
| `stages[].blocked_by` | string | A | 0.25.0 | A: present exactly when `status` is `not_evaluated`: the stage that blocked it |
| `stages[].message` | string | A | 0.25.0 | A: present exactly when `status` is `failed` |
| `stages[].stage` | string | P | 0.25.0 | open: objects, refs, ref-update-schema-trust, wal-replay, wal-persistence, rollback-drafts, wal-record-schema, active-wal-metadata, commit-witness, publication-reclassification, commit-index, lifecycle-cache, wal-ordering, received-refs, local-tag-trust, object-connectivity, appended-file-tails; the document lists them in this order, and the text of `prikk verify` prints `received-refs` and `local-tag-trust` after `refs` |
| `stages[].status` | string | P | 0.25.0 | closed: evaluated, failed, not_evaluated, halted; `not_evaluated` is a shipped spelling |
| `temp_files` | object | P | 0.61.0 | **the temporary files an atomic replace left beside `FORMAT`, `cache/` and `containers/`** (0.61.0): a file written whole beside its destination and renamed over it, so removing one loses nothing. **A live writer's temporary is in neither list** |
| `temp_files.stale` | array | P | 0.61.0 | the temporaries whose writer is **judged gone** (their name proves they were made on this machine and the pid in it is not running); `prikk doctor --remove-stale-temps` removes them, and the way out `stale-temps` says so; empty when there is none |
| `temp_files.stale[]` | object | P | 0.61.0 | one temporary |
| `temp_files.stale[].path` | string | P | 0.61.0 | its path, from the repository's root: `.prikk/cache/commit-index.v2.tmp.<pid>.<token>.<random>` |
| `temp_files.stale[].pid` | integer | P | 0.61.0 | the pid in its name |
| `temp_files.unjudgeable` | array | P | 0.61.0 | the temporaries whose writer **cannot be judged** (an old-style name, another machine or pid namespace); only `doctor --remove-stale-temps --force` removes them, a person's decision (the way out `unjudgeable-temps`, `manual`); empty when there is none |
| `temp_files.unjudgeable[]` | object | P | 0.61.0 | one temporary |
| `temp_files.unjudgeable[].path` | string | P | 0.61.0 | its path, from the repository's root |
| `temp_files.unjudgeable[].pid` | integer | P | 0.61.0 | the pid in its name |
| `temp_files.unjudgeable[].reason` | string | P | 0.61.0 | closed: old-style-name, other-machine-or-namespace, machine-not-established, pid-unreadable; why its writer cannot be judged |
| `trailing_partial_bytes` | array | P | 0.60.0 | the containers that end in a trailing partial record; empty when there is none |
| `trailing_partial_bytes[]` | object | P | 0.60.0 |  |
| `trailing_partial_bytes[].bytes` | integer | P | 0.60.0 | the bytes after the last sound record; never `0` (a container without a tail is not listed) |
| `trailing_partial_bytes[].container` | string | P | 0.60.0 | open: active-wal, author-keys, object-index, pointer-index, received-index, ref-log, trust-anchor (0.63.0, format 10), trust-chain, trust-keys, trust-policy, trust-witness, unaccepted-log (format 12), pointer-index-generation-log, received-index-generation-log, trust-policy-generation-log, \<type\>-objects |
| `unreached_objects` | array | P | 0.54.0 |  |
| `unreached_objects[]` | object | P | 0.54.0 | {object_id, object_type}: an object no ref reaches (0.71.0: a tag a removed received ref named is one too) |
| `unreached_objects[].object_id` | string | P | 0.54.0 | the object |
| `unreached_objects[].object_type` | string | P | 0.54.0 | its type (`patch`, `block`, `ref-state`, `blob`; **0.71.0: `tag`**) |
| `unreached_withheld` | boolean | P | 0.60.0 | **true exactly when the text withholds its list of unreached objects because a writer holds the active lock**: that writer's unpublished objects are not leftovers. `unreached_objects[]` is unchanged and lists what the read found; read the pair as: `unreached_withheld` true means the list may hold a writer's work in progress |
| `unverifiable_author_signatures` | integer | P | 0.57.0 |  |
| `verdict` | object | P | 0.25.0 |  |
| `verdict.failed_conditions` | array | P | 0.25.0 |  |
| `verdict.failed_conditions[]` | object | P | 0.25.0 |  |
| `verdict.failed_conditions[].id` | string | P | 0.25.0 | open: stage-failure, item-failure, active-wal-metadata-integrity, commit-witness-integrity, commit-witness-substituted-earlier-record, blocking-ref-publication, publication-trust, commit-index-divergence, lifecycle-cache-divergence; since 0.64.0 `commit-index-divergence` only for an entry `commit` would trust (any other disagreeing entry is `warning_counts.commit_index_stale_entries`) |
| `verdict.failed_conditions[].message` | string | P | 0.25.0 |  |
| `verdict.ok` | boolean | P | 0.25.0 |  |
| `warning_counts` | object | P | 0.60.0 | one integer per kind of warning line the text prints, always all of them; a kind with no warning is `0`. **The sum is the number of `warning:` lines plus the `signature-envelope` lines of the text** |
| `warning_counts.anchor_not_read` | integer | P | 0.63.0 | `0` or `1`: a format-9 repository holds a sound anchor of the trust chain, which format 9 holds the chain to and never adds to (0.64.0; 0.63.0 counted any anchor file there and did not read it) |
| `warning_counts.appended_file_tails` | integer | P | 0.60.0 | an appended file (ref log, trust keys, trust policy, ...) with an incomplete tail |
| `warning_counts.block_state_unreached` | integer | P | 0.60.0 | a block nothing reaches whose state this version cannot read |
| `warning_counts.commit_index_stale_entries` | integer | P | 0.64.0 | a commit-index entry that disagrees with its file and that `commit` does not rely on (it reads the file again); one it would rely on is not a warning: `commit-index-divergence` in `verdict` |
| `warning_counts.commit_witness_unreadable` | integer | P | 0.60.0 | `0` or `1`: the session's acknowledgment history is unreadable |
| `warning_counts.current_branch_unresolved` | integer | P | 0.60.0 | `0` or `1` |
| `warning_counts.generation_log_deductions` | integer | P | 0.60.0 | a container whose generation log named no live slot |
| `warning_counts.interrupted_appends` | integer | P | 0.60.0 | an interrupted append to an object container |
| `warning_counts.non_ascii_paths_in_old_format` | integer | P | 0.60.0 | `0` or `1`: one warning for every non-ASCII path in a format-6 or format-7 repository |
| `warning_counts.object_container_tails` | integer | P | 0.60.0 | an object container with an incomplete tail |
| `warning_counts.object_index_interior_damage` | integer | P | 0.60.0 | `0` or `1` |
| `warning_counts.object_index_trailing_partial` | integer | P | 0.60.0 | `0` or `1` |
| `warning_counts.object_temp_files` | integer | P | 0.60.0 | **retired (0.61.0): always `0`.** A non-authoritative object publication temporary, a class nothing has written since format 3; the key stays so a 0.60.0 reader keeps an integer there |
| `warning_counts.pointer_index_trailing_partial` | integer | P | 0.60.0 | `0` or `1` |
| `warning_counts.retired_slot_tails` | integer | P | 0.60.0 | a retired slot left an incomplete tail by a compaction cut short |
| `warning_counts.sealed_path_collisions` | integer | P | 0.60.0 | a sealed block holding two paths that are one name |
| `warning_counts.signature_envelope` | integer | P | 0.60.0 | a signature envelope warning |
| `warning_counts.stale_temp_files` | integer | P | 0.61.0 | a temporary file an atomic replace left, whose writer is judged gone: made on this machine, its pid not running (0.61.0) |
| `warning_counts.unjudgeable_temp_files` | integer | P | 0.61.0 | a temporary file whose writer cannot be judged: an old-style name, another machine or pid namespace (0.61.0) |
| `warning_counts.unreached_objects` | integer | P | 0.60.0 | a block or ref state nothing reaches (`0` while a writer holds the lock: see `unreached_withheld`) |
| `warning_counts.unreferenced_remnants` | integer | P | 0.60.0 | an unreachable object that names a missing one |
| `warning_counts.wal_trailing_partial` | integer | P | 0.60.0 | `0` or `1`: the active WAL ends in an incomplete record |
| `ways_out` | array | P | 0.60.0 | the way out of each finding `verify` names, in the order the text prints them. **It can be non-empty when `verdict.ok` is `true`:** three kinds are warnings, `stale-temps`, `unjudgeable-temps` and `ref-publication` (for a leftover file in `refs/tmp`); every other kind stands beside a failed condition. Read `verdict.ok` for the verdict, not the length of this list |
| `ways_out[]` | object | P | 0.60.0 |  |
| `ways_out[].kind` | string | P | 0.60.0 | open; a kebab-case id of the kind of finding (`ref-publication`, `stage-incomplete`, `publication-key-not-adopted`, `publication-unsigned`, `retirement-point-not-held`, `publication-signature-invalid`, …; since 0.72.0 `unaccepted-log`: the log of work taken back is damaged inside or missing, repair `manual`, and the sentence names `prikk doctor --unaccept-all --plan-only`, not the sound copy) |
| `ways_out[].message` | string | P | 0.60.0 | the sentence the text prints; prose, not promised |
| `ways_out[].repair` | object | N | 0.60.0 | the typed repair, **decided from the finding, never parsed from `message`**; `null` for a way out with no typed repair (none today) |
| `ways_out[].repair.action` | string | P | 0.60.0 | closed: command, sound-copy, wait, manual; **`prikk` never runs a repair** |
| `ways_out[].repair.argv` | array | P | 0.60.0 | `prikk`'s arguments only, never a program name, a path to an executable or a shell string; empty unless `action` is `command`. **`argv` names no repository: run it in the repository whose report it is, the directory `verify` ran in.** **Neither adopting a key nor `seal` is ever an `argv`**: a trust decision and an authoring decision are a person's |
| `ways_out[].repair.argv[]` | string | P | 0.60.0 | one argument; a ref name, only one that passes `prikk`'s rule for its kind of ref (otherwise the repair is `manual`) |
| `ways_out[].repair.plan_first` | boolean | P | 0.60.0 | **true means run it with `--plan-only` first**; a consumer that runs a repair without a person must |

## `worktree-status-report-v1`

**Command:** `prikk worktree-status --format json`. **Exit codes:** 0 clean; 1 changes (the report) or a refusal (`refusal-v1`). **Since:** 0.38.0. The worktree against the replay baseline of a ref.

| path | type | presence | since | notes |
|---|---|---|---|---|
| `behind_ref` | string | N | 0.56.0 | the ref the worktree is behind, else `null` |
| `changes` | array | P | 0.38.0 |  |
| `changes[]` | object | P | 0.38.0 |  |
| `changes[].authoring` | string | P | 0.39.0 | closed: authored, refused; `refused` comes with `refusal` |
| `changes[].detail` | string | P | 0.38.0 | prose, not promised. **Since 0.64.0 a mode change of a tracked file is a `modified` entry:** *tracked file mode differs from the baseline (now executable)* or *(no longer executable)*, and *tracked file bytes and mode differ from the baseline (…)* where the content changed too; none of these is a new `kind` |
| `changes[].kind` | string | P | 0.38.0 | closed: missing, modified, untracked, unsupported-path |
| `changes[].path` | string | P | 0.38.0 |  |
| `changes[].refusal` | string | N | 0.39.0 | why `commit` would refuse this path; `null` when `authoring` is `authored` |
| `clean` | boolean | P | 0.38.0 | true when there is no change |
| `current_branch` | string | N | 0.42.0 | the branch `.prikk/current-branch` names, **open or closed** (0.66.0; `null` on a closed one before). `null` means one thing: the pointer names a branch that does not exist, or cannot be read. On a closed branch no command defaults to it, and a writer given it as `--ref` refuses (exit `1`) with the closed-branch sentence, as a plain `commit` does (`seal` with nothing queued says there is nothing to seal instead); `branch-closed` is that refusal's id, which no writer prints yet (none has a `--format json` form) |
| `declarations` | array | P | 0.38.0 |  |
| `declarations[]` | object | P | 0.38.0 |  |
| `declarations[].content_changed` | boolean | N | 0.43.0 | `null` for every resolution but `rename`, and for a rename whose destination is not a regular file |
| `declarations[].mode_changed` | boolean | N | 0.43.0 | as `content_changed` |
| `declarations[].new_path` | string | P | 0.38.0 |  |
| `declarations[].old_path` | string | P | 0.38.0 |  |
| `declarations[].refusal` | string | N | 0.39.0 | `null` unless `commit` would refuse this declaration |
| `declarations[].resolution` | string | P | 0.43.0 | open: rename, deletion, deletion-ignored, never-tracked, refused |
| `queued_elsewhere` | string | N | 0.38.0 | the other ref that holds queued commits, else `null` |
| `ref` | string | P | 0.38.0 | the ref the worktree was compared with |
| `refused_count` | integer | P | 0.39.0 |  |
| `refused_declaration_count` | integer | P | 0.43.0 |  |
| `repository` | string | P | 0.38.0 |  |
| `schema_version` | string | P | 0.38.0 | closed: worktree-status-report-v1 |
| `skipped` | array | P | 0.70.0 | what the walk named and did not read, sorted by path; `[]` with none. Before 0.70.0 a nested repository's files were `changes` entries |
| `skipped[]` | object | P | 0.70.0 |  |
| `skipped[].detail` | string | P | 0.70.0 | prose, not promised |
| `skipped[].kind` | string | P | 0.70.0 | open: nested-repository (a `.prikk` below the worktree root, which `commit` never reads, at any depth) |
| `skipped[].path` | string | P | 0.70.0 | the `/`-separated path of the entry (`sub/.prikk`) |
| `tracked_files` | integer | P | 0.38.0 |  |
| `unchanged_files` | integer | P | 0.38.0 |  |

## Reading a row

`path` is the dotted path from the document's root; `[]` is an element of an array. `type` is the type when the value is not `null`
(`string or integer` where a field can be either). `presence` is P, N or A as above. A row that names an object or an array is the container
itself; its children have rows of their own.


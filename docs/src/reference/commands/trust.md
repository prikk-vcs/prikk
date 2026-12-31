# Commands: Trust

## `trust`

```sh
prikk trust maintainer add --key-id ID --public-key HEX [--format json]
prikk trust maintainer remove --key-id ID [--plan-only]
prikk trust maintainer retire --key-id ID [--reason TEXT] [--at REF=BLOCK ...] [--plan-only]
prikk trust maintainer rotate --from ID --to ID --public-key HEX [--at REF=BLOCK ...]
prikk trust maintainer list [--format json]
prikk trust maintainer check --key-id ID [--format json]
prikk trust statement add|remove|retire|rotate|move-earlier ... --trust-tip HASH --in-history BLOCK --out FILE
prikk trust apply FILE [--format json]
prikk trust export FILE
prikk trust import FILE [--format json]
prikk trust author list [--format json]
prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]
```

`trust maintainer` changes and lists the maintainer keys this repository accepts, and `trust author` lists the author keys it has recorded and retires one. `trust statement` and `trust apply` make a trust change beforehand and apply it, and `trust export` and `trust import` give a fresh repository the trust record of another. What a signature proves and how the trust chain works: [Trust and Threats](../trust-threat-model.md).

### What `trust` does

#### `trust maintainer add`

`trust maintainer add --key-id ID --public-key HEX` adopts one maintainer key.

- **A key id stays bound to the first public key it was adopted with, also after `trust maintainer remove`.** The id travels in every signature, and a changed key under a familiar id is what trust on first use exists to catch. Offering a different key for such an id refuses, and nothing is written.
- **A public key is adopted under one key id, ever.** `add`, `rotate` (to `--from`'s own key too) and `trust apply` refuse a public key that the trust record has bound to another id, whether that id is adopted, retired or removed.
- **Re-adding a removed id with its original key works,** unless that key was retired under another id. A retired key is not adopted again, with no exception.
- **A key id is a name.** `legacy-maintainer`, `author`, `maintainer` and any label that is not of the shape below claim nothing, and stay accepted. Two cases are refused before anything is written, because they mislead: a key id of the shape prikk derives (`ed25519-` and 16 lowercase hex digits) that is not this key's own, and a public key that can verify nothing. A reader takes that shape for a fingerprint, and signing already refuses a key-id file that holds one. `setup` applies the same check to `PRIKK_MAINTAINER_KEY_ID`, before it creates anything. Whether a public key can verify is decided by the crypto library, not by a list of bad keys.
- **`newly_added` in `trust-add-v1`** is `false` only for the repeat of an id that is adopted with the same key. Re-adding a removed id with its original key is `true`, because the adopted set gained the id (the key's own record was already kept and is not rewritten). `adopted_count` is the `adopted maintainer keys: N` line of the text.

#### Keys already bound to an id

- **Reading accepts a binding that `add` refuses.** A repository that already binds such an id or key keeps verifying. `trust maintainer list` marks the binding with a `note:` line, in words that say what is wrong and do not call the repository damaged. `keys[].defect` and `defect_message` in `trust-list-v1` say the same ([JSON](../json.md#trust-list-v1)).
- **A repository can hold one public key under two ids.** A new one is refused, as above. Nothing about such a repository is refused. `trust maintainer list` marks each row of a key adopted as more than one id: `note: this public key is also adopted as <id>`, and `keys[].also_adopted_as` lists the other ids in adoption order (`[]` for a key under one id). The rows and their order do not change.
- **`retire`, `rotate --from` and `remove`, and each one's `--plan-only`,** say that the key stays adopted as the other id, and still seals, and what it signs there counts. They name what stops it: `prikk trust maintainer retire --key-id <other>` (what it signed so far keeps verifying), or `remove --key-id <other>` (what it signed stops verifying; `--plan-only` first shows what).
- **Where the other id holds the only adopted key left,** `retire` and `remove` refuse the last key, so the words name a new key and the step that hands the place over: `prikk key generate --out <path> --role maintainer` (on Windows `prikk key generate`) and `prikk trust maintainer rotate --from <other> --to <its id> --public-key <its public key>`.
- **`remove`'s result line says what stops, not everything.** What was signed under the removed id stops verifying: a block it sealed does, a block the other id sealed does not. Where the plan found nothing signed under it, the line says `nothing stops verifying`, as the plan does.
- **`doctor` names only the harmful state:** an id that was retired or removed whose key is still adopted as another. A key under two ids that are both adopted harms nothing and gets no line ([Integrity](../integrity-recovery.md#doctor-issue-catalog)).

#### What `add`, `remove`, `retire` and `rotate` write

- **In a repository of format 9 to 12,** `add` and `remove` append one unsigned record to `.prikk/trust/transitions.container` and never read a seed. At format 10 and later the chain's anchor is written after it. The chain, the root epoch and the trust tip: [Trust and Threats](../trust-threat-model.md#the-trust-chain).
- **A repeat after a kill** finds the change made and writes nothing.
- **In a repository of format 6, 7 or 8,** `add` and `remove` append a policy snapshot, and no chain exists. `prikk setup` writes the root epoch while there is no chain.
- **`retire` and `rotate`** write one unsigned record, never read a seed, and refuse in a repository of format 6, 7 or 8, naming `prikk format upgrade`. A repeat after a kill finds the record at the trust tip and writes nothing.
- **A torn tail of the chain** is reported by `verify` as a warning, `trailing partial trust chain bytes: N` (for the witness, `trailing partial trust witness bytes: N`). `prikk doctor --repair-tails` truncates it: the chain and its witness are among the files `prikk doctor --repair-tails --plan-only` lists.
- **A chain that is not whole** is blocking. A whole chain prints nothing, and an unsigned transition is never a warning: [Trust and Threats](../trust-threat-model.md#the-trust-chain), and the codes in [Integrity](../integrity-recovery.md#doctor-issue-catalog).

#### `trust maintainer retire` and `rotate`

- **`retire --key-id K` ends K's authority from a point.** With no `--at`, the point is every local ref's current tip (heads and tags), so nothing already in the repository stops verifying.
- **`--at <ref>=<block>` (repeatable)** counts from an earlier block of that ref instead. Work K signed after it stays in that ref's history and stops verifying for good: nothing re-signs history. A block that was never the tip of its ref is refused.
- **`verify` and the refusals name the way on in place,** from the point. No sentence advises copying the old tip's files, because a thief's change made in a stopped block would come along. The walk is in [Troubleshooting](../../guide/troubleshooting.md#prikk-trust-signed-after-retirement-a-key-signed-after-its-point).
- **`--reason TEXT`** (1 to 1,024 bytes, no control character) is recorded and shown.
- **`rotate --from K1 --to K2 --public-key HEX`** is one record: K1 is retired, K2 is adopted, and K2 is checked as `add` checks a key.
- **`--plan-only`** (on `retire` and `remove`) prints, by object kind, what would stop verifying and every ref that holds it, and writes nothing. At the default point it says that nothing would stop.
- **Each reads the trust set once,** so the answer is the same whether the key left before the command started or while it ran.
- **What counts, the rollback rule and received history:** [Trust and Threats](../trust-threat-model.md#retiring-and-rotating-a-key).

#### Moving a retired key's point earlier

`retire --key-id K --at <ref>=<block>` of a key that is retired already moves K's point earlier. It needs format 11 or 12.

- **It writes one unsigned record** that every point already recorded must reach. A reader counts a block of K only if all of them reach it, so a point can only go earlier, never later.
- **The new point must be within every present point** and name only refs a present point names. A point equal to the present one is `nothing to do: K's point is already where --at names it`: exit `0`, nothing written.
- **`--plan-only` is checked the same way** and prints, beside the other keys' blocks after the point (`<n> block(s) on <ref> (J: 1)`), the way on in place.
- **`retire` of a retired key without `--at`** is refused, naming `--at` (and `--to 11` where the repository is at format 10), unless that retirement is still the trust tip and the command is the same one. With the same `--reason` it is the repeat after a kill, writes nothing and exits `0`. With another `--reason`, or none after one, it is refused in the same words, exit `1`.
- **At format 9 or 10 the move is refused** before anything is written. The sentence names `prikk format upgrade --to 11` and says that a prikk that does not know format 11 then cannot open the repository (`unsupported format version: 11`).
- **`trust statement move-earlier`** makes the statement `trust apply` accepts for it. A `retire` statement of a key that is already retired is refused, naming `move-earlier`. `trust import` of a record that holds such a move into a repository of format 9 or 10 is refused before any write, naming the same upgrade.

#### `trust maintainer remove`

- **`remove` asks that the key's signatures never count,** and exits `0` exactly when that already holds.
- **A key that was removed or never adopted:** `remove --plan-only` prints `nothing to plan: <how it left>` and `remove` prints `nothing to do: <how it left>`. The words are `K is not adopted any more (it was removed)` or `K is not an adopted key`. Both exit `0`.
- **A retired key** is refused by both, and nothing changes.

#### `trust statement` and `trust apply`

- **`trust statement add|remove|retire|rotate|move-earlier … --out FILE`** signs one trust change with the local maintainer seed (as `seal` finds it) and **opens no repository**.
- **The trust tip and the block** are copied from the `for a statement:` line of `trust maintainer list`. A `retire`, `rotate` or `move-earlier` takes its point as `--at <ref>=<block>:<ref-state>` (repeatable), copied from the `for a statement:` line of `trust maintainer retire --plan-only`.
- **It prints** the action, the signer, the trust tip and the coverage sentence: `applies where the trust record is this one and a local branch or tag holds block B: this repository and its copies`. The file is never written over another.
- **`trust apply FILE`** reads no seed and checks, before any write: format 9 or later; that the file decodes; that its signer is adopted at this repository's trust tip (not removed, not retired) and its signature verifies; that its trust tip is this repository's; that a local branch or tag holds its block; and that the action is valid at that tip.
- **Then it appends one signed record** and prints the transitions under the tip, the adopted keys before and after, and the trust tip before and after. A repeat after a kill writes nothing and exits `0`.
- **What a statement covers and what it does not stop:** [Trust and Threats](../trust-threat-model.md#statements-a-trust-change-signed-beforehand).

#### `trust export` and `trust import`

- **`trust export FILE`** writes the repository's whole trust record to a **new** file, never over one: the root epoch's policy, every key it binds, and the chain's records, byte for byte. It reads no seed, opens the repository for reading and takes no lock.
- **The file is the one state it read:** it reads the policy, the keys and the chain once, whether or not a trust change lands beside it.
- **`trust import FILE`** gives the record to a repository **with no trust record** (made by `init`, before any `trust maintainer add`). The stage then answers every trust question as the source does, trust tip included. It checks everything before the first write: that the stage has no record, or holds a prefix of this file's, that the file decodes, and that the chain derives. It prints each key (`adopted`, `removed` or `retired`), the transitions and the trust tip.
- **A repeat after a kill completes an import this file started.** The import writes a journal, `.prikk/trust/import.journal`, naming the file, before its first write, and removes it after its last. `prikk doctor` reports a left-over journal ([Integrity](../integrity-recovery.md#doctor-issue-catalog)).
- **A repository that holds exactly this record** writes nothing and exits `0` with `"imported": false`.
- **Nothing else adopts from the file.** It is a deliberate adoption, and the file carries no history and no seed ([Trust and Threats](../trust-threat-model.md#giving-a-fresh-stage-the-live-repositorys-trust)).

#### `trust maintainer list`

- **In a repository of format 9 to 12** it shows the chain after the adopted keys, then `trust tip: <hash>` and `for a statement: --trust-tip <hash> --in-history <tip block>`. The tip block is the tip of the current branch. Every repository has a trust tip: where there is no chain it is the hash of the root epoch.
- **A repository with no block** prints `--trust-tip` and says a statement cannot be made there yet, because a statement names a block a local branch holds.
- **A closed current branch** is read as every reader reads it, and the line names its tip. A statement made from it applies, because a closed branch is a local branch that holds the block.
- **Where the current branch has no block yet or cannot be read** (damaged refs: `verify` and `doctor` report them), or `.prikk/current-branch` is empty, unusable or names a branch that does not exist, the keys, the chain and the trust tip print as always. `for a statement:` says that no statement can be made there and why. No other branch's block is offered in its place.
- **It reads no seed.** A repository of format 6, 7 or 8 has no chain lines. A damaged chain refuses the list: it fails closed, like every reader of the adopted set.
- **`--format json`** prints `trust-list-v1`, with `trust_tip`, `chain[]` and `for_a_statement` always present ([JSON](../json.md#trust-list-v1)).

#### `trust author list`

- **It lists every author key id this repository has recorded, with its public key.** The keys are recorded on first sight, bound to their id for this repository, and confer no authority; the first line of the text says so.
- **A key is recorded** by the authoring path, or by a `sync accept`, `bundle import` or `archive import` that carried it, and is checked against nothing. The list is for comparing: `prikk key public --role author` on the author's machine prints the key it should match, all 64 digits.
- **The same key** is printed beside a patch's key id in `show` (`author <id> (sound), key <hex>`, or `key not recorded here` where none is), and as `public_key` in `status --format json`, `sync pending --format json` and `sync accept --format json`. The meaning of each `outcome` and `public_key` pair is one table in [JSON](../json.md#the-author-key-a-patch-names).
- **It adopts nothing, trusts nothing and writes nothing,** and takes no seed. One line per key, in key id order. An empty list says `no author keys are recorded here` and exits `0`, in every repository format.
- **An id with two different keys** (a state an older release left) has both lines marked `two keys recorded for this id`, and one sentence after the list says to compare each with `prikk key public --role author`. `--format json` is `trust-author-list-v1`, one entry per id, with `public_keys` an array, so a reader that keys the list by id loses nothing.
- **A damaged entry refuses the list** (exit `1`, the container's own sentence). `prikk verify` fails over the same damage and names the same ways out, and a patch's `author` then reads `unreadable`: the same reader answers both. A trailing partial tail does not refuse it: the entries before it are whole.

#### `trust author retire`

`trust author retire --key-id ID [--reason TEXT] [--plan-only]` retires one author key **in this repository** and writes one record of the trust chain: the id, its role, the point as `trust maintainer retire` takes it, and the reason. It needs format 12 (`prikk format upgrade --to 12`). It is for a machine that is lost or stolen: whoever holds the seed can still sign as that author, and `sound` could not tell them from you. What a retirement says and does not do: [Trust and Threats](../trust-threat-model.md#retiring-an-author-key-and-work-taken-back).

- **A patch under the key that is not on a local branch** (queued, pending from a `sync accept`, or received) reads `retired` where it read `sound`: in `show`, and per patch in `status --format json`, `sync accept --format json` and `sync pending --format json`. `invalid` and `unverifiable` stay. Work already on one of your branches stays `sound`, whoever wrote it.
- **The text of `sync accept` and `sync pending`** gains one more line, not indented, per retired key that has work there. It reads ``retired author key: 2 of these patch(es) are under ed25519-…: `prikk sync pending --format json` names them, and `prikk sync unaccept <patch-id>...` takes them back``. In `sync accept`, *these* is what the artifact carried and is pending here. Nothing is printed when there is none.
- **`commit` and `rollback-draft` refuse to sign with the key,** under the lock, before the first write (`author-key-retired`). The sentence prints the two files of the key by path and the route to a new key of the platform where it is printed: [the route](start.md#the-route-to-a-new-key-per-platform). `key status --role author` and `trust author list` say `retired`.
- **It is local.** Your other machines, and anybody you sent work, still call the key's work `sound` until they run it too. `verify` prints nothing for `retired`, and there is no un-retire.
- **There is no question and no `--yes`.** The run prints what `--plan-only` prints (the counts, and what to do to keep a pending patch `sound`: seal it first), without the advice that is too late.

### Options of `trust`

| option | meaning | default |
|---|---|---|
| `--key-id ID` | the key id to add, remove, retire or check; for `trust author retire`, the author key id; for a statement, the key the action is about | required |
| `--public-key HEX` | the public key: 64 lowercase hex digits | required for `add` and `rotate` |
| `--from ID`, `--to ID` (`rotate`) | the key that gives up its place, and the key that takes it | required |
| `--reason TEXT` (`retire`, `author retire`) | recorded and shown: 1 to 1,024 bytes, no control character | none |
| `--at REF=BLOCK` (`retire`, `rotate`; repeatable) | count from this earlier block of the ref instead of the current tip. In a statement: `<ref>=<block>:<ref-state>` | the current tip of every local ref |
| `--plan-only` (`remove`, `retire`, `author retire`) | print what would change, and write nothing | the real run |
| `--trust-tip HASH` (`statement`) | the trust tip the statement is made for | required |
| `--in-history BLOCK` (`statement`) | a block that a local branch or tag of the repository holds | required |
| `--out FILE` (`statement`) | the file to write. It is never written over another | required |
| `FILE` (`apply`, `export`, `import`) | the statement to apply; the file to write (never over one); the file to read | required |
| `--format json` (`add`, `list`, `check`, `apply`, `import`, `author list`) | print the JSON document of the command | text |

### What `trust` refuses

Every refusal is exit `1` and writes nothing, unless a code is given. Under `--format json` a refusal of `add` is a `refusal-v1` document with `"command": "trust-maintainer-add"`, the id in the first column below, and the sentence in `message`. Where each id is defined: [JSON](../json.md#refusals-refusal-v1).

| refusal | the program says (first words) | way out |
|---|---|---|
| `add`: an id adopted with another key (`maintainer-key-id-adopted-with-different-key`) | `maintainer key id <id> is already adopted with a different public key. …` | A distinct id: its maintainer signs under one (a key made by `prikk key generate --out <path>` has one). Adopt it with `add --key-id <that id> --public-key <its public key>` |
| `add`: a removed id and another key (`maintainer-key-id-bound-to-removed-key`) | `maintainer key id <id> is not currently adopted (it was removed), but it stays bound to the public key it was first adopted with, …` | Re-add the id with its original key, or use a distinct id |
| `add`, `rotate`, `apply`: a public key bound to another id that is adopted (`maintainer-key-bound-to-another-id`) | `cannot adopt <id>: this public key is already adopted, as <other>, …` | Nothing to adopt: the key signs as `<other>`. A rotation to the key's own id needs a new key: `prikk key generate --out <path> --role maintainer` (on Windows `prikk key generate`), then the same `rotate` with it |
| the same, where that id is retired (`maintainer-key-bound-to-another-id`) | `cannot adopt <id>: this public key was retired as <other> by transition <n>, and a retired key is not adopted again, under any id. …` | A retired key is not adopted again. Adopt a new key made by `key generate` under its own id |
| the same, where that id was removed (`maintainer-key-bound-to-another-id`) | `cannot adopt <id>: this public key was adopted as <other> and removed, …` | Add it back as `<other>`: `add --key-id <other> --public-key <hex>`. What `<other>` signed verifies again |
| `add` of a retired id | `cannot adopt <id>: it was retired by transition <n>, and a retired key is never adopted again, under this id or any other.` | Make a new key and adopt it under its own id |
| `add`: an id of the shape `ed25519-` and 16 hex digits that is not the key's own (`maintainer-key-id-not-the-keys`) | ``key id <id> has the shape of a fingerprint (`ed25519-` and 16 hex digits) but is not this key's own id; …`` | Adopt it as `--key-id <its own id>` (`prikk key public` prints it), or use a label that does not start with `ed25519-` |
| `add`: a public key that can verify nothing (`maintainer-public-key-unusable`) | `public key <hex> cannot verify any signature: it is a small-order point, …` | Adopt the key that `prikk key public` prints for the seed, with its own id |
| `add`: a malformed argument (`maintainer-key-id-malformed`, `maintainer-public-key-malformed`) | ``--key-id `<id>` is not a key id: …``, ``--public-key `<hex>` is not a public key: …`` | The message names the argument and what it must be |
| `add`: an id that differs from an adopted one only in case (`refused`) | `invalid name: case-insensitive maintainer key id collision involving: <id>` | Use another id |
| `add`, `remove`: a chain with a torn tail | the sentence names `prikk doctor --repair-tails` | Run it |
| `add`, `remove`: a damaged chain | the sentence names the sound-copy sequence | [Integrity](../integrity-recovery.md) |
| any command that writes: a lock that is held (`lock-conflict`) | `lock conflict: …` | Wait, and run the command again |
| `remove` of the last key | `cannot remove the last trusted maintainer key; a repository policy must not be explicitly empty` | Adopt another key first |
| `retire` of the last key | `cannot retire <id>: it is the last adopted key, …` | Adopt a new key first, or `rotate --from <id> --to <its id> --public-key <hex>` |
| `retire`, `rotate` in a repository of format 6, 7 or 8 | the sentence names `prikk format upgrade` | Upgrade |
| `retire`, `rotate` of a key that is not adopted | `cannot retire <id>: <id> is not an adopted key. …` | `prikk trust maintainer list` shows what is adopted |
| `remove` of a retired key, with or without `--plan-only` | ``cannot remove <id>: <id> was retired by transition <n>; what it signed before its point still counts, and `remove` cannot change a retired key. …`` | `retire --key-id <id> --at <ref>=<block>` moves its point earlier |
| `retire --at` of a block that was never the tip of its ref | ``<block> was never the tip of <ref>; `prikk log --positions --ref <ref>` lists the blocks it was`` | Name a block from that list |
| `retire --at` of a ref with no history | `<ref> has no published history, so no block was ever its tip` | Name a ref that has history |
| `retire` of a key that is retired, without `--at`, also a repeat with another `--reason` (or none after one) | ``cannot retire <id>: <id> was already retired by transition <n>, and `retire` without `--at` does not move its point. …`` | `retire --key-id <id> --at <ref>=<block>` |
| `retire --at` of a retired key, to a point that is not earlier | `cannot move <id>'s point to the place --at names: it is not before the point <id> has now, …` | Name a block each `--at` ref's history holds before that point, on a ref that point names |
| `--reason` that is empty or holds a control character | `a retirement's reason holds a control character` or `is not empty (leave it out to give none)` | Correct it |
| `statement`: a missing `--trust-tip`, `--in-history`, `--out` or `--at` (exit `2`) | `trust statement add requires --in-history (…)` | Give it |
| `statement`: an `--at` that is not `<ref>=<block>:<ref-state>` (exit `2`) | ``--at takes <ref>=<block>:<ref-state> (the `for a statement:` line of `prikk trust maintainer retire --plan-only`), not "<value>"`` | Copy the `--at` from that line |
| `statement`, `export`: a file that exists | `cannot create <file>: File exists (os error 17) (a statement is never written over a file)` | Name a new file |
| `apply`: a signer that is not adopted (`statement-signer-not-adopted`) | `the statement is signed by <id>, which is not adopted here at this repository's trust tip (…)` | A new statement from the signer of an adopted key |
| `apply`: a repository below format 9 (`chain-needs-upgrade`) | `` `trust apply` records a transition in the trust chain, which a format-<n> repository does not have; run `prikk format upgrade` … `` | Upgrade. Nothing was written |
| `apply`: a file that does not decode (`input-undecodable`) | the decoder's sentence | Name the statement file |
| `apply`: a signature that does not verify (`statement-signature-invalid`) | `the statement's signature does not verify against <id>'s adopted key: the file was changed, or it was not signed by that key` | A new statement from that signer |
| `apply`: another trust tip (`statement-trust-tip-mismatch`) | `the statement was made for trust tip <a>, and this repository's is <b>: the trust record has moved (or this is another repository). …` | Ask the signer for a statement made with `--trust-tip <b>` |
| `apply`: a block that no local branch or tag holds (`block-not-in-history`) | `block <id> is in no local branch or tag's history here, so this statement was not made for this repository …` | Ask the signer for a statement made with `--in-history <block>`, from the `for a statement:` line |
| `apply`: an action that is not valid at the trust tip (`statement-action-invalid`) | the sentence of the verb that would refuse it | A new statement |
| `apply` of a statement that would remove or retire the last adopted key (`last-maintainer-key`) | the sentence of `remove` or `retire`, above | Adopt a key first |
| `export`: no key ever adopted (`no-trust-record`), or a trust container with a torn tail | for the tail, the sentence names `prikk doctor --repair-tails` | Run `trust maintainer add` first, or the repair |
| `import`: a repository that holds a record and has no journal of this file's, a prefix of the file's record included (`trust-record-exists`) | ``this repository already has a trust record (…), and `trust import` only gives one to a repository that has none … Nothing was written`` | A new stage made by `prikk init` |
| `import`: a different file over a partial import (`trust-record-exists`) | the same, and the two ways on | `prikk trust import` of the file the journal names, or a new stage by `prikk init` |
| `import`: a chain into a repository of format 6, 7 or 8, or a record with a point move or an author retirement into one of a lower format than that record needs (`chain-needs-upgrade`) | the sentence names `prikk format upgrade` | Upgrade |
| `import`: a chain that does not derive (`imported-chain-does-not-derive`) | the sentence names the record | Nothing was written; export again from a sound repository |
| `author retire`: an id with no recorded author key here | ``no AUTHOR key <id> is recorded in this repository: `prikk trust author list` shows the ids that are. Nothing was written`` | Read the list |
| `author retire`: a repository below format 12 | ``retiring an AUTHOR key needs repository format 12, and this repository is format 10: `prikk format upgrade --to 12` moves it there. …`` | Upgrade |
| `commit`, `rollback-draft`: an author key retired here (`author-key-retired`) | ``author key <id> was retired in this repository, so commit will not sign with it; to use a new key: …`` | The sentence names the files to move and the key to make |
| `commit`, `rollback-draft --append-inverse`: a chain that is not whole | the sentence `seal` uses | Queues nothing; your files stay as they are. A torn tail stops neither |
| `author list`: a container with a damaged entry | the container's own sentence | `prikk verify` names the same ways out |
| `author` with another subcommand, or `trust` with no subcommand (exit `2`) | `usage: …` | Use a subcommand of the invocation lines |

A chain that is not whole, and the codes `verify` prints for it: [Integrity](../integrity-recovery.md#doctor-issue-catalog).

### Output of `trust`

`trust maintainer check` exits `1` for an id that is not adopted.

```text
$ prikk trust maintainer add --key-id lab --public-key 73bfc53e3d90b88186119e36743f0b2dd86d8a6dddc46e85db999bc1806bf6af
trusted maintainer key: lab
adopted maintainer keys: 2
$ prikk trust maintainer remove --key-id lab
revoked maintainer key: lab
nothing stops verifying: no object a local ref reaches depends on lab; `prikk trust maintainer add --key-id lab --public-key <hex>` with its original public key adds the id back
$ prikk trust maintainer add --key-id lab --public-key 73bfc53e3d90b88186119e36743f0b2dd86d8a6dddc46e85db999bc1806bf6af
trusted maintainer key: lab
adopted maintainer keys: 2
$ prikk trust maintainer rotate --from lab --to lab3 --public-key d85e7975f7d7c37903764a081cf6dd46c2cfc302927c8a1d4d8f9d23fbad4147
rotated maintainer key: lab to lab3
lab is retired from the current tip of 1 ref(s): everything in this repository now stays verifying
lab3 is adopted from this record on
trust tip: 8a7388d15341ff02cf303012be934b5632be771a7bdbddad8205393116bb3aa2
$ prikk trust maintainer check --key-id nobody
not trusted: nobody
```

`trust maintainer list` prints the adopted keys, the chain and the trust tip:

```text
adopted maintainer keys, in adoption order:
  1. ed25519-264fb717d9c9a51a  264fb717d9c9a51a5a67853a316b1ed73608c601f4932073c2a1b0786f6ff1b0
  2. lab3  d85e7975f7d7c37903764a081cf6dd46c2cfc302927c8a1d4d8f9d23fbad4147
note: adopting a key moves no ref by itself; from then on this repository accepts what that key signs, its seals, branch changes and closures included
trust chain, 4 transition(s), oldest first:
  1. add lab  unsigned
  2. remove lab  unsigned
  3. add lab  unsigned
  4. rotate lab to lab3  unsigned
trust tip: 8a7388d15341ff02cf303012be934b5632be771a7bdbddad8205393116bb3aa2
for a statement: --trust-tip 8a7388d15341ff02cf303012be934b5632be771a7bdbddad8205393116bb3aa2 --in-history 20621354f531a99033d6a9f8c4d5d1664c981be66ce8c806479256cb582e42bf
```

A chain line is `<seq>. <action> <key id>  unsigned`, `signed by <id>`, or `signed by <id> (block <block>, trust tip <hash>)` where a statement made it. With no transition the line is `trust chain: no transitions yet`.

`trust author list` and `trust author retire`:

```text
$ prikk trust author list
author keys recorded on first sight, bound to their id for this repository, and conferring no authority.
  ed25519-6c86a55c86db0a5c  6c86a55c86db0a5c4698cad09c9526dbe6740e6ddcfa8eaaeaffca9280ded714
$ prikk trust author retire --key-id ed25519-6c86a55c86db0a5c
retired author key ed25519-6c86a55c86db0a5c from now
  stay sound: 4 patch(es) already on a local branch (heads/main, tags/t1)
  …
trust tip: 86826dca63b86b0dbbffe63a2b51c2565acdb02be3e177548b4f205211ad47aa
```

`trust author list` then ends the key's line with `(retired)`. A second run: `nothing to do`, exit `0`.

`--format json` prints one document and nothing else: `trust-add-v1`, `trust-check-v1`, `trust-list-v1`, `trust-apply-v1`, `trust-import-v1` or `trust-author-list-v1`. The field rows of each are in [JSON](../json.md#trust-add-v1). `trust apply --format json` prints a `refusal-v1` for each refusal above that has an id.

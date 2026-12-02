# RFC 172 — Who may author, who may seal, and how a repository's trust changes

**Status.** **ACCEPTED 2026-11-28 by the owner.** Proposed 2026-11-27 by the architect, from the 0.59.0 H design round (H1 to H3a2,
`rfcs/handoffs/171-who-may-author-who-may-seal/`).
- **The owner's words, in order:**
  - §7 items 1 to 3: *"Your recommendations are almost approved. However, verify carefully they match my fundamental philosophy."*;
  - §7 item 4: *"Yes. However, just in case, verify they match my fundamental philosophy, and also prikk's goals, problems to solve,
    and philosophy."*, then *"All approved."* on the verified version;
  - the whole RFC: accepted when asked, 2026-11-28.
- **The architect's reading:**
  - the design is accepted as it stands here, with every verification change folded in:
    - four places for items 1 to 3 (§7);
    - five for item 4 (§7 item 4);
  - **Stage 1 is §2, C, D and E; Stage 2 is A and B2. B1 is not built** (§6; ROADMAP row, on a consumer's word);
  - **placed by the 0.60.0 scope (owner, 2026-11-28; §6 amended):** §2, D and E in 0.60.0; A, then C on A, then B2 in 0.61.0;
  - **§8 (planeter's reading) accepted the same day.**
- **Nothing here is built.** H's builds are **0.60.0 at the earliest.**
- **Both consumers who asked to read the design before anything is built have answered** (inklkunn and planeter, 2026-11-28; §7). planeter
  read the letter, not this RFC, and will say where it does not serve them.
- **Already in 0.59.0, because each is a released defect or describes shipped behaviour** (not part of this proposal):
  - `setup --*-seed-out` and `key generate --out` refuse a missing or unwritable seed directory before anything is written (H2c, H2d,
    H2e);
  - the lock judge reads a holder reaped mid-look as gone (H2d);
  - the page "an author proposes, the receiving maintainer seals", written against today's binary (H3b).

**Two fixed rules hold against every part:**
- **no state that no command clears:** prikk never freezes a repository whose every seed is lost;
- **no claim wider than the mechanism:** every check says what it is checked against.

## 1. What is true today (measured on the 0.59.0 candidate: H1, H2, H3a)

- **Key custody:**
  - `commit` needs the author seed. `seal`, `merge`, `branch create`/`close`, `tag create`, `sync build`, `sync seal`, `bundle import
    --adopt` and `ref complete` (even `--plan-only`) need the maintainer seed. Everything else needs neither.
  - **An author-only machine can commit and queue, and nothing else.**
  - **A same-account process can read any seed of that account:** the separation of author and maintainer is an OS boundary (another
    account, a container), never a prikk check.
- **Delivery:**
  - **Route 1:** the author repository seals under its own maintainer key, which the receiver has not adopted. The author runs `sync
    build`; the receiver runs `sync accept` (no seed), reviews `sync pending`, and runs `sync seal --claims`, which re-seals under the
    receiver's key. **Claims read `Unverifiable`, which is the expected answer.** The receiver's seed-holding steps read only the
    receiver's own repository.
  - **An unsealed queue has no delivery path.**
  - **"Route 3"** is the maintainer sealing a handed-over `.prikk` in place. **It lends the maintainer's key to whatever the author's
    repository holds:** with a block in the copy sealed under the author's own adopted key, the maintainer's `sync build` signed claims for
    it, and the receiver read them as `Sound` under its own key. **Route 3 is refused as a delivery path.**
- **Trust:**
  - **`trust maintainer add` and `remove` are unsigned and need no key.** The policy container holds snapshots of the adopted set, not
    events.
  - A copy cannot tell who adopted a key.
  - **Removing a key fails `verify` for every object it signed** (per sealed generation: a block, a ref-state and a ref-update; plus
    tags and their records). Re-adding the same key restores it.
  - With every seed lost, an unsigned `add` reopens the repository.
  - `verify` fails on received history (`remotes/`) signed by keys the receiver never adopted, while `received refs: N, 0 failed`.

## 2. Authoring and delivery (ruled in H2 and H2b)

1. **Route 1 is the proposal path.**
   - The author repository is made with `setup --author-seed-out <a> --maintainer-seed-out <m>`. That adopts only its own new maintainer
     key and leaves the receiver's key directory untouched.
   - It is used with `PRIKK_AUTHOR_SEED_FILE` and `PRIKK_MAINTAINER_SEED_FILE`.
   - **`key status <repo> --role maintainer` is the witness:** `binding: matches` with the exports, `not-adopted` without them.
   - **The page's rules:**
     - never run a command that reads your maintainer seed in a repository someone else wrote or handed you;
     - never run `setup` for an author repository in the receiving maintainer's key directory without both seed-out flags;
     - the bundle route is not for proposals.
2. **`setup` reusing a key says so:** `reusing the maintainer key <id> from <dir>`. It does not refuse.
3. **The refusals on a machine holding an author key and no maintainer key** gain a clause naming the first step: make a maintainer key
   for this repository with `key generate --role maintainer --out <path>`, then the trust line it prints, then
   `PRIKK_MAINTAINER_SEED_FILE`.
   - **Each sentence is true in every state it is shown in.** An author-only machine and a maintainer who deleted both files read the
     same, so no sentence names "the receiving maintainer".
   - **The not-trusted refusal lists the adopted ids.** `key status` gains one text line in the same state.
4. **`key generate --role author|maintainer`:** next steps per role. With no `--role`, the output is byte-identical to today's.
5. **The author key per patch** is printed by `show`, by `status --format json` and by **`sync pending`** (route 1's review surface), in
   text and JSON (additive).
6. **`ref complete --plan-only` needs no seed.**
   - It prints the configured key id, from its `.key-id` file, and what the real run will need.
   - **It exits 0 where it refused (exit 1) for a missing seed.**
   - The real run still proves the seed.
   - The test is portable: a seed path that is a directory.

## 3. How a repository's trust changes

### A. The chain: every transition recorded, none of them refused

- **An append-only `trust/transitions.container`.** Each record is `{ seq, previous_record_hash, action, signed_by, signature }`; the
  signature, when present, covers the canonical bytes including `previous_record_hash`.
- **Actions:** `Add { key_id, public_key }`, `Remove { key_id }`, `Retire { key_id, point }`, `Rotate { from, to, public_key, point }`.
- **The one-step verbs never sign** (`trust maintainer add`, `remove`, `retire`, `rotate`). They write an **unsigned** record with
  today's arguments, exit codes and output, and they **never read a seed.**
  - *Architect's ruling over H3a2's "sign when an adopted seed is present".* A signed record is a portable authorization (B2). A one-step
    command that signs whenever a seed happens to be present would mint one in any copy the maintainer is handed.
  - **That is route 3 again, and worse:** handed a copy of a forge's `.prikk` and asked to "add my key", the maintainer's signed record
    applies to the forge itself, because the two share a trust tip (B2).
  - **So signatures come only from the explicit command for them, `trust statement` (B2).**
- **The current set** = the root epoch (today's policy, read as written, unsigned) + the chain. **Once a chain exists, the policy
  snapshot is not rewritten.**
  - Every reader goes through one function that derives the set, so a transition is **one durable append**, and the snapshot is no second
    state to fall behind (§4).
  - *Ruling over H3a2's snapshot-as-cache.*
- **`trust maintainer list`** shows the chain, each record marked `unsigned` or `signed by <id>`, and ends with **`trust tip: <hash>`**,
  the hash of the chain's last record.
  - The trust tip of a repository with no chain is the hash of its root epoch, so every repository has one.
  - **"Trust tip" is a deliberate name:** a ref's tip block (what `retire` snapshots, C) is a different thing, and one word for both
    would confuse.
- **`verify`:**
  - **prints nothing about the chain while it is whole.** A line that decides nothing is noise, and consumers parse `verify`'s text.
    `trust maintainer list` shows the chain (architect's verification against the owner's philosophy, 2026-11-28);
  - **two blocking findings:** `PRIKK-TRUST-CHAIN-BROKEN` (a record that does not link) and `PRIKK-TRUST-TRANSITION-INVALID` (a claimed
    signature that does not verify against the key adopted at that point);
  - **an unsigned transition is never a warning:** nothing clears a past transition, so a warning for it would be unactionable.
- **What the chain closes: nothing about route 3, under any option.** The author can adopt the receiver's public key in the author's own
  repository, unsigned, or signed by the author's own key. **A chain checked only from its own root is self-attesting:** whoever writes
  `.prikk` writes the root (external ack 043). **It gives evidence and the two relative checks below, not a lock.**

### B. The only checks that mean something are relative to what the checker already holds

- **B1, a prefix: "this copy's chain extends one I hold."**
  - `archive verify <new> --extends <old.archive>`, or `--extends-trust-tip <hash>` (the trust tip a reader kept from `trust maintainer list`), is
    read-only. It answers `extends yours by N transitions` or `diverges from yours at transition S` (exit 1).
  - **`archive import` runs it against the importing repository's own chain** and prints the result. With no chain of its own it says
    *"nothing to compare against; the carried chain is checked only against itself"*.
- **B2, a key I already trust: a statement.**
  - **`trust statement add|remove|retire|rotate … --trust-tip <hash> --in-history <block-id> --out <file>`** signs with the local
    maintainer seed. **It opens no repository:** the trust tip and the block are given explicitly, read beforehand from one line of `trust
    maintainer list` (which reads no seed; §7 item 4). The seed-holding process
    reads no repository at all.
  - **`trust apply <file>` needs no seed.** It checks:
    - that the signer is adopted at this repository's current trust tip (a retired or removed key cannot sign);
    - that the statement's trust tip **equals** this repository's (no replay into a later state, no reordering);
    - **that a local ref's history holds the statement's block** (`block-not-in-history`; §7 item 4).
    It then appends the record, signed.
  - **What a statement means, stated plainly:** with no repository identity (settled), **a statement is valid in every repository whose
    trust tip is `--trust-tip` and whose local history holds the `--in-history` block.** A copy shares its original's trust tip until either moves, so **a statement signed "for a copy" is also a statement
    for the original.** That is why it is made only by this deliberate command, with the trust tip in the maintainer's own hands.
  - **And unrelated repositories can share a trust tip.** Two repositories whose trust records are the same have the same tip, for
    example two set up with the same maintainer key (the documented second-project flow) and no transition since. **A statement made for
    one would then apply to the other.** Repositories have no identity (settled), so the trust record alone cannot tell them apart. **Their
    histories can:** the statement names a block a local ref holds (§7 item 4, approved 2026-11-28).
    - **So `trust statement` prints what it covers:** the trust tip, the number of transitions under it, the adopted keys at it, and the
      block, with the words *"applies where the trust record is this one and a local branch or tag holds block B: this repository and
      its copies"*.
    - **`trust apply` prints what it adds** before it appends.
    - The test: two repositories set up from one key directory, one statement. **It applies to the first and is refused by the second**
      (architect's verification, 2026-11-28; changed by §7 item 4).
  - **For planeter's forge:** apply only statements signed by a key the forge's repository already adopts. That stops a stolen web token
    adding a key. **It does not stop whoever can write the forge's `.prikk`.**
- **What each copy can check:**

  | copy | what it can check |
  |---|---|
  | `archive export` → `import` | carries the chain; **B1 against the importer's own chain** |
  | a `.prikk` copy | is the repository |
  | `bundle` and `sync` artifacts | **carry no chain.** The receiver judges signatures by its own policy, as today |

### C. Retire and rotate from a recorded point; `remove` unchanged

- **The point is a snapshot of ref tips:** per ref, the tip block and tip ref-state, or `--at <ref>=<block>`. **An object signed by the
  retired key counts if and only if it is reachable from the snapshot:**
  - a block that is an ancestor-or-equal of a recorded tip;
  - a ref-state or ref-update in that ref's log up to the recorded ref-state;
  - a tag the snapshot lists.
- **Anything the key signs afterwards does not count:** a new block, a fork, a new tag. **That includes a rollback record:** a ref-state
  after the point that moves a ref back to an old block is not counted, though the block it names is.
- **`retire --key-id K [--at …] [--reason …]`:** an earlier point says that what K signed after it, legitimate work included, stops
  verifying.
  - **The way out for such work, named before anything is written** (architect's verification, 2026-11-28: no state that no command
    clears):
    - after an earlier point, a ref whose history passes through an object K signed after it fails `verify` for good: the object stays in
      that ref's history, and nothing re-signs history;
    - **`retire --plan-only` names every such ref and object** first;
    - **the refusal and `verify`'s way out name the sound-copy sequence from the point:** a new repository made from the history up to
      the point, and the later work re-authored under a trusted key;
    - **the build tests that sequence end to end,** to `verify` 0.
  - **At the default point (the current tips) nothing fails,** and that is the form the help leads with.
- **`rotate --from K1 --to K2 --public-key …`:** one record. A hand-over signed by K1 is `trust statement rotate` plus `trust apply`.
- **`remove` keeps its meaning** ("this key's signatures never count"). It gains `--plan-only`, as does `retire`, printing by object kind
  what would stop verifying (stikk 023).
- **Without the chain** (bundle, sync), a retirement is local to the repository that recorded it.

### D. Received history

- **An object reachable only from `remotes/` and signed by an unadopted key is `PRIKK-TRUST-RECEIVED-UNADOPTED`, info,** with the key id and
  the line that adopts it.
  - **Its sentence says plainly that the history is not verified:** *"received history signed by <key>, which this repository has not
    adopted, is not verified"*. So an exit 0 cannot read as "everything verified".
  - **In `--format json` it has its own array** (`received_unadopted[]`), **never an item of `publication_trust_issues[]`.** That array
    keeps its meaning, "every item blocks" (RFC 174 §4.1, no severity in `verify`), which planeter's delivery rule reads. (Architect's
    verification, 2026-11-28.)
  - **`received_unadopted[]` is P: always present, empty when there is none,** from the release that changes the exit code, which
    names the change in `### Output changes` (planeter's condition, 2026-11-28). A reader that does not know the array then meets it on
    every report, never only when it holds an item.
- Anything reachable from a local ref stays blocking.
- **This changes an exit code planeter reads:** exit 1 becomes exit 0. **planeter says change it, on the condition above** (their delivery
  refuses any received ref before it reads `verify`, and will also treat any item of `received_unadopted[]` as blocking).

### E. Who first sealed a block

`show <block>` and `log` (text and JSON) print `recognized by <key id> (<outcome>)`, from the claim container that already holds it. **No
claim-format change.** In route 1 the claim signer is the author repository's key.

## 4. One transition's crash cases

**A transition is one append** (the snapshot is not rewritten once a chain exists).

| killed | state | way out |
|---|---|---|
| before the append | unchanged | repeat the command |
| inside the append | a torn tail | **writers refuse and name `doctor --repair-tails`, which truncates it.** Nothing was applied |
| after the append | done | a repeat finds the identical record at the trust tip and writes nothing (idempotent) |
| a damaged record inside the chain | `PRIKK-TRUST-CHAIN-BROKEN` | **writers fail closed;** `doctor` names it. No automatic repair: it would change what is trusted |

**The build's test is the real-kill sweep over the append,** as for every other writer.

## 5. Every consumer case

| case | served by | what stays impossible |
|---|---|---|
| inklkunn 1: rotation, old key not kept adopted | `rotate`; a K1-signed hand-over by statement | **without the chain, the receiver must still adopt K1 to verify old blocks** |
| inklkunn 2: a lost key as a recorded state | `retire --reason lost` (unsigned, or a statement by another adopted key) | **a lost key cannot sign its own retirement** |
| inklkunn 3: a stolen key, from a point on | `retire --at` at the last good block per ref (the rollback rule holds) | **prikk cannot know when the theft was;** legitimate work after the point stops verifying |
| inklkunn 4: permanent removal, re-created and re-signed | the new repository is a new root | **linking old to new: repositories have no identity** |
| planeter 1: `remove` fails `verify` | `retire`; `remove --plan-only`; the wording (0.59.0 step 0 G) | |
| planeter 2: every key lost, frozen? | **never frozen:** an unsigned record is always possible | |
| planeter 3: `verify` on received history | D | the exit code is theirs to accept |
| planeter's forge: keys added only on a signed statement | B2 | **whoever writes the forge's `.prikk`** |

## 6. Format steps, price, output changes

- **Format steps:**
  - **the transitions container,** a repository-format step: an older prikk refuses by the format marker, and `format upgrade` writes
    nothing;
  - **the archive's chain section, a 14th section kind, written only when a chain exists.** *Not built: its one reader was B1 (§8 item 2).* An archive of a repository with no chain
    stays readable by older readers.
  - **No claim-format step.**
- **Two stages, so time is spent only where a consumer needs it:**
  - **Stage 1** is §2, C, D and E. It serves every case in §5 that lives inside one repository: planeter 1, 2, 3, Q2 and Q3, and
    inklkunn 1 to 3 for a repository that keeps its own records. **C does not need A:** a retirement is one more kind of record in the
    trust policy container. **That is Stage 1's one format step,** a policy-record kind an older prikk refuses by the format marker.
  - **Stage 2** is A and B: the chain, statements and prefix checks. It serves what crosses repositories: planeter's forge accepting only
    signed statements, and inklkunn's readers checking that a later archive continues an earlier one.
  - **Amended by the owner, 2026-11-28, with the 0.60.0 scope** (*"Accepted."*, `.git-exclude/scratch/0.60.0-scope-proposal-v1.md`
    §2):
    - **the parts that write no trust record are built in 0.60.0, with RFC 174:** §2, D and E;
    - **the parts that write trust are built together in 0.61.0, in the order A, then C on A, then B2.**
    - **So C writes chain records** (`Retire`, `Rotate`, §3A), and the policy-record kind below is not built.
    - **The reason:** C built first would give a retirement two encodings for good, and the repository format two steps in two
      releases. Stage 2 is now certain to be built (planeter), so that cost has no return.
  - **Stage 2 is built only if planeter or inklkunn, having read this, say they will use it.** The letter asks them.
  - **Their answers (2026-11-28) split Stage 2:**
    - **A and B2 are built:** planeter's forge will apply statements, and their RFC 013 (a maintainer adds a key by a delivery) waits for
      them instead of a convention file in users' repositories. A is needed with B2: an applied statement is a signed record `verify`
      checks.
    - **B1 (`archive verify --extends`, and `archive import`'s comparison against the importer's chain) is not built:** neither consumer
      would use it. planeter decides continuity from the live repository it holds; inklkunn keeps no chain of archives. It waits on a
      consumer's word (ROADMAP row).
- **The price:** about 1,500 lines across `prikk-store`, `prikk-cli` and `verify` (H3a2 §7, less the snapshot rewrite and the one-step
  signing).
- **Tests:**
  - every action;
  - every tampering;
  - the legacy read (unchanged `verify` and `list`);
  - **the real-kill sweep;**
  - **the rollback case;**
  - a statement for another trust tip, by an unadopted key, and replayed;
  - **`trust statement` opening no repository;**
  - **the one-step verbs opening no seed.**
- **`### Output changes`:**
  - new verbs and flags;
  - `trust maintainer list`'s chain and trust tip;
  - `verify`'s three finding ids, and `received_unadopted[]` in its JSON;
  - **D's exit code;**
  - `show`/`log`'s `recognized by`;
  - the §2 sentences and fields;
  - **`ref complete --plan-only`'s exit code.**

## 7. For the owner: four decisions, all approved, each with the architect's recommendation

**The owner, 2026-11-28:** *"Your recommendations are almost approved. However, verify carefully they match my fundamental philosophy."*
**The architect's reading:**
- recommendations 1 to 3 below are approved, subject to that verification (4 came later, from planeter, and was approved the same day under the same verification);
- **the verification found four places in this RFC that did not hold, now corrected:**
  - the `verify` chain line (§3A);
  - unrelated repositories sharing a trust tip (§3B);
  - the way out after `retire --at` (§3C);
  - D's place in JSON and its sentence (§3D);
- it also found one dependency in item 2 (below), now stated.
- **The RFC as a whole stays proposed** until the owner accepts it.

Each was reviewed against the owner's philosophy: clean, safe and secure, robust; nothing that confuses; less is more; time; no
unactionable warning; no state that no command clears; no claim wider than the mechanism.

1. **Is a per-task author key ever bound to a person? Recommended: no.** A key stays an artifact, as today: "continuity only, not a trust
   decision".
   - **Security, and the claim it would make:** prikk cannot establish who a person is. A binding would be a label typed by whoever writes
     `.prikk`, and a receiver would read it as proof of authorship: a claim wider than the mechanism.
   - **The settled rule:** repositories and keys carry no identity (*repositories are anonymous*). A person field would reopen that.
   - **Less is more:** what a reviewer needs is the key id per patch (§2.5) and the message. Who stands behind a key is the consumer's own
     record, outside prikk.
   - **What the user sees:** nothing new; the key id in `show`, `status` and `sync pending`.
2. **May an operator freeze a repository's trust deliberately (`trust lock`, after which unsigned records are refused)? Recommended: no.**
   - **A state that no command clears:** a locked repository whose every seed is later lost can never adopt a key again, and nothing
     prikk ships could reopen it. That is the one outcome the first fixed rule forbids.
   - **It protects less than it appears to:** a process that can write `.prikk` can truncate the chain to before the lock, and the result
     is consistent with itself (ack 043). The lock would stop only honest use of prikk's own unsigned verbs, which is the consumer's policy
     to decide, not a repository state.
   - **What serves the need instead:** a forge that wants "signed transitions only" applies only statements (B2), and judges continuity
     against what it holds, by its own rule, with no state in the repository. (B1 would have reported `extends yours by N transitions (S
     signed, U unsigned)`; it is not built, since planeter checks continuity from its live repository: §6.)
   - **This rests on Stage 2** (statements and prefix checks), which is built only on a consumer's word (§6). **If it is not built, nothing
     in prikk serves "signed transitions only",** and the recommendation is still no lock: a forge then keeps that rule by not running the
     unsigned verbs, outside prikk.
   - **What the user sees:** no `trust lock` command, and no repository that can be stuck.
3. **D: `verify` reports received-only history under an unadopted key as info (exit 0 where it exits 1 today). Recommended: yes, and put
   to planeter before the build.**
   - **Clearer:**
     - the import already says the received pointer is not trusted;
     - `received refs: N, 0 failed` already agrees;
     - today's exit 1 tells a user their own repository failed verification over history they never adopted.
   - **Actionable and clearable:** the finding names the key and the adopt line, and goes away on adoption or `received remove`.
   - **Safe:** anything reachable from a local ref stays blocking. A consumer that must gate on "nothing unadopted is present" gates on
     `received_unadopted[]` being empty in `--format json` (§3D).
   - **Not misleading:** its sentence says the received history is not verified, so exit 0 does not read as "everything verified".
   - **The cost:** an exit code changes, and planeter's delivery rule reads it. The letter asks them first; they may keep a stricter gate
     on the id.

4. **May a statement be bound to the repository it is for? (planeter, 2026-11-28.) APPROVED by the owner, 2026-11-28** (*"Yes. However,
   just in case, verify they match my fundamental philosophy, and also prikk's goals, problems to solve, and philosophy."*). **The
   architect's reading:** approved, subject to that verification. **The verification changed five things, folded in below:**
   - the flag's name;
   - which block to name;
   - what `verify` checks later;
   - the coverage sentence;
   - where the maintainer reads the two values.

   **Binding is by a block the repository's history holds, never by an identifier.**
   - **The problem (§3B):** a statement is valid in every repository whose trust tip it names, and unrelated repositories with the same
     trust record share a tip. **On a forge that hosts many projects of the same maintainers, that is the common case.** A `remove` or
     `retire` made for one project, applied to another, takes a key out where nobody meant it. That is recoverable (an unsigned record is
     always possible), but wider than what the maintainer signed for.
   - **The mechanism:** `trust statement … --trust-tip <hash> --in-history <block-id> --out <file>`, **with `--in-history` required**
     (exit 2 without it).
     - **The signature covers the block id,** like the trust tip, so neither can be swapped.
     - **`trust apply` refuses unless the history of a local ref holds that block.** `remotes/` never counts, so a proposer cannot plant
       it by sending a proposal; a received ref counts only after a person adopts it.
       - The refusal is `block-not-in-history`. **Every check comes before the first write:** the signer adopted at the tip, the tip
         equal, the block held.
       - **Its message names the block, and the way out a person can type:** ask the statement's signer for one made with
         `--in-history <block>`, where `prikk trust maintainer list` shows the block to give. Or use the unsigned verb.
     - **The ancestry check is one function,** shared with `log --after`'s `not-an-ancestor` (RFC 174 §7), and it stops at the first
       ref that holds the block. Its cost is one parent read per block walked, on a rare command, and the page says so.
     - **`verify` checks the record's signature, block id included. It never re-checks that the block is still held.** That was
       `apply`'s precondition at its moment. Re-checking it later would turn an `uncommit` of that block into a finding that no command
       clears.
   - **Which block (measured on 0.59.0, 2026-11-28):**
     - **two repositories started independently with the same file, message and key get different root blocks,** because every
       created node's id is a fresh 256-bit draw (`crates/prikk-store/src/node/node_id_gen.rs`);
     - **but a root is shared by every repository started from the same history,** for example projects a forge makes from one template
       by import. So the root is the wrong block to name.
     - **The block to name is the current branch's tip.** Once a project has a commit of its own, its tip is its own, and the tip stays in
       the history as the branch grows.
     - If the tip later leaves the history (`uncommit`), the statement refuses, which is the safe direction.
   - **Where the maker reads the two values:** `trust maintainer list` (which reads no seed) ends with one copyable line,
     `for a statement: --trust-tip <hash> --in-history <tip block>`. The maker never chooses a block. A repository with no block yet prints
     `--trust-tip` and says a statement cannot be made there yet.
   - **What a statement then means, stated plainly (printed by `trust statement` and by `trust apply`):** *"applies where the trust record
     is this one and a local branch or tag holds block B: this repository and its copies"*.
     - Unrelated repositories no longer share a statement, nor do projects made from one template once each has a commit of its own.
     - **What binding cannot separate is a copy,** which holds the same trust record and the same history (§3B, unchanged).
     - The maker still reads both values from the repository they mean, so **a hostile repository can only show values it copied from
       another one,** and a statement for those is a statement for that other repository. That is why `trust statement` prints what it
       covers.
   - **Not an identity, so the settled ruling stands** (`docs/src/reference/non-goals.md`, "Repository identity"; the trust model's
     *"Repositories are anonymous"*):
     - a block id is content, built from patch ids, and the ruling places identity in keys and patch ids;
     - the statement asserts nothing about which repository it is. It states a precondition, and the receiver checks it against what it
       holds. That is §3B's own rule, and the model's: *"The receiver is the sole authority over its own store."*
     - **`trust statement` still opens no repository and reads no ref:** both values are given.
   - **Two limits, stated plainly:**
     - a repository with no block yet cannot be named; its trust changes by the unsigned verbs, as at setup;
     - **a key lost across N repositories takes N statements,** one per repository. That is what binding means.
   - **The price:**
     - one required flag, one check and one refusal id;
     - one line in `trust maintainer list`;
     - **three hostile tests:**
       - an unrelated repository with the same trust tip refuses;
       - a block held only under `remotes/` refuses;
       - **`verify` stays clean after the bound block is uncommitted.**
   - **§3B changes accordingly:**
     - the "unrelated repositories share a trust tip" paragraph names this remedy;
     - the two-repositories test expects a refusal in the second repository.
   - **The alternatives, and why not:**
     - **unchanged, with the coverage printed:** every forge must route statements by itself, and one that forgets is open. planeter:
       *"so that no forge has to remember to"*;
     - **a random value in the root epoch, so tips never collide:** that is a repository identifier by another name, refused permanently on
       the non-goals page.
     - **`--holding` as the flag's name** (the first draft): prikk already says "holder" for a lock's holder (`lock-conflict`'s
       `holder_pid`), so in a trust command it would read as the key's holder.
   - **What the user sees:**
     - one more flag on `trust statement`, its value copied from one line of `trust maintainer list`;
     - the block printed with the trust tip;
     - one refusal that names what to ask for.

**And the staging (§6): Stage 1 in 0.60.0, if the owner accepts this RFC; Stage 2 only on a consumer's word.**

**The consumers' answers so far (2026-11-28):**
- **inklkunn: Stage 1 serves their three cases, and "Stage 2 we would not use":**
  - their backups copy a repository whole;
  - their permanent removal makes a new root;
  - they keep no chain of archives.
  They also say the unsigned-record rule is "what our operators need most".
- **planeter (2026-11-28, from the letter; they have not yet read this RFC itself and will say where it does not serve them):**
  - **D: change the exit code,** on the condition that `received_unadopted[]` is always present (§3D, now written in);
  - **B2: yes, their forge will apply statements,** and their RFC 013 waits for them;
  - **B1: not now,** since they judge continuity from the live repository they hold;
  - **one request: bind a statement to its repository** (item 4);
  - retire and rotate from a point: nothing of theirs depends on them today.
- **So Stage 2 is A and B2, without B1** (§6). Release scheduling is the owner's.

## 8. Amendment 1 (the architect, 2026-11-28): planeter's reading of this RFC

**ACCEPTED by the owner, 2026-11-28** (*"Accepted."*), items 1 to 3.

From planeter's letter of 2026-11-28 (*"RFC 172, read: where it serves our RFC 013, and three questions"*). **It serves their RFC 013:**
their forge runs `trust apply` with no seed, applies a statement only to the repository it was delivered for, and withdraws its own
convention file. They asked three questions. **The owner is told, and may refuse items 2 and 3, which change the design.**

1. **When the format marker moves: only by `prikk format upgrade`, never by itself.** This is the rule format 8 already follows
   (`docs/src/reference/release-compatibility.md`, RFC 168): the upgrade is explicit, idempotent and one-way, and nothing prompts it except
   a command that needs it.
   - **A repository that is never upgraded keeps working exactly as today, trust changes included.** `trust maintainer add` and `remove`
     write today's records, and no chain exists there.
   - **A verb that needs the chain refuses there, naming `prikk format upgrade`, and writes nothing:** `retire`, `rotate`, `trust apply`,
     and `--plan-only` where it reads the chain.
   - **So a server's prikk can be rolled back until a repository is upgraded,** and hosted repositories are not all moved at once.
   - **A repository made by 0.61.0 or later is format 9 from the start** (`init` writes the current format, as format 8's precedent; the
     owner, 2026-11-30, with the 0.61.0 scope, `.git-exclude/scratch/0.61.0-scope-proposal-v2.md` decision 2). The rollback above holds
     for every existing repository. **A format-9 repository's bundles and archives declare format 8,** since nothing they carry needs 9
     (item 2: the chain never travels), so a 0.60.0 receiver imports them.
   - **§6 is read so:** the transitions container is a format step, and `format upgrade` writes only the marker. The chain begins with
     the first transition after the upgrade.
2. **No chain section in archives.** §6's "14th section kind" had one reader, B1 (`archive verify --extends`), which is not built.
   - **Without B1, the section would be bytes that nothing reads,** so it is not written. It returns with B1, if B1 is ever built, and is
     then inert like sections 10 and 11.
   - **`archive import`, `bundle import` and `sync accept` never adopt a key, a transition or a retirement from an artifact.** That is
     today's rule for the archive's trust sections (`docs/src/reference/archive-format.md`: *"carried as an inert record, never adopted on
     import"*). `--adopt` lands refs under the receiver's own adopted set, never a carried key. **The page says it for the chain too,
     and a test pins it:** an import of an archive from a repository with retirements and a chain leaves the importer's adopted set and
     trust tip unchanged.
3. **The chain travels only in a copy of the repository.** planeter's delivery builds a fresh stage that trusts the live repository's
   keys, then replaces the live repository by it. With a chain, the stage would start a chain of its own, and the live one would be lost
   at the first delivery.
   - **This is by design for every artifact (item 2).** An unsigned record cannot be replayed as a statement either: a statement is
     signed.
   - **What works with today's mechanisms:** make the stage **a copy of the live repository** (`.prikk` whole: "a copy is the
     repository", §3B; the backup guide already names it the real backup). Then import the delivered archive into it. The stage then
     holds the live chain, trust tip and retirements, and trusts exactly the live repository's keys, which is their RFC 008 D-2.
     - **Two conditions, both theirs:** the copy is taken while no writer runs, and `verify` on the stage passes before it replaces the
       live repository.
   - **If their stage must be fresh,** a `trust export` / `trust import` pair is the shape: a trust-record artifact, imported only into a
     repository with no trust record, keeping every record and so the trust tip. A repeat after a kill completes a prefix. **It is built
     only on their word, after they say whether the copy serves.**

**The 0.60.0 scope proposal's notice for 0.61.0 is corrected by item 1:** a trust change does not move a repository's format. Only
`format upgrade` does.

## 9. Amendment 2 (the architect, 2026-11-30): `sync pending`'s text keeps its shape

From the 0.60.0 J-3/J-4 series review (`.git-exclude/reviewed/0.60.0-J-3-J-4-series-review-v1.md`). **A narrowing of §2 item 5. The owner is
told, and may refuse it.**

- **§2 item 5 asked for the author key per patch "in text and JSON" in `show`, `status --format json` and `sync pending`.**
- **We promised planeter in writing** (`.git-exclude/upstream/planeter/send/2026-10-31-reply-three-answers-and-the-fixed-strings.md`) that
  `sync pending`'s text form keeps its shape: the header line `pending (accepted, unsealed) patches: N`, then **one id per line**. Their
  driver compares the list before and after a `sync accept`.
- **So `sync pending` carries the author key in `sync-pending-v1` only** (`patches[].author`), and its text is unchanged. `show <patch>` prints
  the author line in text for a person reviewing one patch.
- `show` and `status --format json` are as §2 item 5 says.

## 10. Amendment 3 (the architect, 2026-12-01; written in the build's commit, wording for the architect's review): what `statement` prints and what `apply` prints

**A settling of an inconsistency between §3B and §7 item 4.**

- §3B has `trust statement` print *"the number of transitions under it, the adopted keys at it"*. §7 item 4 says it *"opens no repository"*. **It cannot know either.**
- **So `trust statement` prints only what it was given and signs:** the action, the signer, the trust tip, the block, and the coverage sentence *"applies where the trust record is
  this one and a local branch or tag holds block B: this repository and its copies"*.
- **`trust apply`, which opens the repository, prints the rest before it appends:** the transitions under the tip the statement names, the adopted keys at it, and what it adds.
  (`trust-apply-v1` carries the same: `transitions_before`, `adopted_before`, `adopted_after`.)
- **A retire or rotate point is given too:** `retire --plan-only` prints a `for a statement: --at <ref>=<block>:<ref-state> …` line, and `trust statement retire` and `rotate`
  require `--at` in that form, so the point is fixed under the signature without the statement reading a ref.

## 11. Amendment 4 (the architect, 2026-12-02): where the trust anchor lives

**ACCEPTED by the owner, 2026-12-02** (*"Accepted."*, to §11.7's three decisions).
**The architect's reading:**
1. **The anchor is a second witness at `.prikk/anchor/trust.container`, outside `trust/`,** written by the one chain append; repository
   format 10; no artifact changes.
2. **Its rule is the witness's:** an absent anchor at format 10 is a refusal, and the way out is today's sound-copy sequence. No new command.
3. **Series 2 builds it in 0.63.0, after the 0.61.0 and 0.62.0 release letters are sent** (the scope's ruling 3). The cut line no longer
   applies.
It is built only as written here. From 0.63.0 Series 1 Part D
(`.git-exclude/review-request/0.63.0-series-1-report.md`; review `.git-exclude/reviewed/0.63.0-series-1-review-v1.md`).
**The cut line stands:** if this is not ruled while 0.63.0's other items are done, 0.63.0 ships without it and the anchor is 0.64.0.

### 11.1 The problem

- **The chain and its witness live side by side in `.prikk/trust/`.**
- **Lose or cut them together,** and the adopted set falls back to the root epoch. That happens with a restore of `trust/` from an old
  backup, a tool that skips files it does not know, or a hand. `verify` and `doctor` exit 0.
- **A key the chain retired, possibly because it was stolen, is adopted again without a word.**
- 0.61.0's CHANGELOG and threat model say this is not caught, so no sentence is false today. **The residual is real.**

### 11.2 What was measured (Part D, on this tree's build)

- **The archive carries the ref log verbatim,** and `archive import --adopt` puts the sender's RefUpdates in the receiver's log,
  byte for byte. **The bundle carries Blocks and no RefUpdate.** `sync` carries neither.
- **A 0.62.0 reader refuses an unknown field** in a Block or a RefUpdate. So a field in either changes the format the bundle or the archive
  declares, and a 0.62.0 importer refuses them.
- **Two copies of one repository, each adding a different key,** have chains of the same length with different tips. **A check against
  an anchor that came from the other copy calls that broken.**
- **Every chain append goes through one function,** which already appends the witness.

**So the two placements the scope named both fail its preference:**
- **an anchor field in each sealed Block** changes the bundle and the archive, and breaks on diverged copies;
- **an anchor field in each ref-log record** (my lean) changes the archive, and breaks on diverged copies through `--adopt`.

### 11.3 The proposal: a second witness, outside `trust/`

1. **The file:** `.prikk/anchor/trust.container`.
   - The witness's own frames: the chain's length and its trust tip, one record per length.
   - **Written by the one chain append, after the chain and the witness.** Every chain writer passes through it: `trust maintainer`,
     `retire`, `rotate`, `trust apply`, `trust import`. A test holds that list.
2. **The rule, wherever the adopted set is derived** (every reader and writer of it, `verify`, `doctor`):
   - **the anchor must exist;**
   - **the chain is never shorter than the anchor;**
   - **at every length the anchor has, its tip is the chain's;**
   - **the chain is at most one record ahead** (a kill between the appends). The next writer completes the witness and the anchor before
     it appends, as it completes the witness today.
   - **Anything else is `PRIKK-TRUST-CHAIN-BROKEN`** (today's finding, with a detail naming the anchor), and **the way out is today's
     sound-copy sequence.** No new command.
3. **Format 10.** A 0.62.0 prikk would append to the chain without the anchor, so it must not write a format-10 repository. **The marker
   stops it,** as format 9's did.
   - **`init` at 10 writes the witness and the anchor, both empty.** That removes today's one ambiguity at format 10: a chain of one record
     with no witness (a kill, or a lost witness) can no longer be confused.
   - **`init --repository-format` offers 8, 9 and 10** (the owner's ruling, 2026-12-02); 8 and 9 are unchanged, byte for byte.
   - **`format upgrade` to 10 derives the set first and refuses on any finding,** so it never seeds an anchor from a broken pair. It then
     writes the anchor from the witness, and the marker last.
4. **No artifact changes.** A format-10 repository's bundles and archives declare 8, as format 9's do, and a 0.60.0 receiver imports
   them. **The anchor travels nowhere,** as the chain does not.
5. **Diverged copies are not called broken.** Only this repository's own appends write its anchor. Nothing received does.

### 11.4 What it catches, and what it does not

| case | format 9 today | format 10, anchored |
|---|---|---|
| the chain and witness deleted | silent; the retired key is adopted again | **broken** |
| both cut at a record boundary | silent | **broken** |
| `trust/` restored from an older backup, the rest newer | silent | **broken** |
| a tool that drops files it does not know (the anchor too) | silent | **broken**: an absent anchor is a refusal, not a fallback |
| the chain alone lost or cut (the witness survives) | broken (0.61.0) | broken |
| **all of `.prikk` restored to one older state** | silent | **silent:** that is a rollback of the whole repository, which no local file can see |
| **someone rewriting the chain, witness and anchor consistently** | silent | **silent:** §3A's self-attesting case (*"whoever can write `.prikk` writes the root epoch"*) |
| a pair lost before the repository was upgraded to 10 | silent | silent: nothing recorded it |

**What it costs** (Part D's prototype): 90 bytes per chain append. The check is one small file read, about 0.1 ms whether the
repository has 10 blocks or 10,000. That is inside the budgets (a writer under 1 ms, `verify` under 2%).

### 11.5 Considered and not taken

- **The Block field and the ref-log field (11.2).** They are stronger only against someone who writes `.prikk` on purpose: forging a
  signed anchor needs a key. **That is §3A's case, which no placement closes.** Every case the anchor is for is a loss, and a loss forges
  nothing.
- **Accepting an anchor that is behind the chain** (an anchor restored from an older backup while `trust/` is newer). That would be
  harmless, but it would be a second rule beside the witness's. **One rule for both files** is simpler to state and to test. The rare
  case has today's way out.

### 11.6 What Series 2 builds and changes, if this is read and accepted

- **The anchor's write, check and format step** as 11.3, with:
  - the crash rows (chain, witness, anchor, each killed between);
  - the real-kill sweep over the new append only;
  - a red control per rule.
- **One measurement first:** whether a 0.62.0 prikk opens a format-9 repository that holds a `.prikk/anchor/` (a `format upgrade` killed
  before the marker). **If it refuses, stop and lay it out.**
- **The words:**
  - the threat model's limit (1) is replaced by the table in 11.4, its last three rows included;
  - its sentence *"What would catch the pair is an anchor that travels with history"* is replaced;
  - the three Rust comments that say a lost chain *"is never silent"* are rewritten against the mechanism;
  - the CHANGELOG gets an `### Upgrading` section for format 10.
- **The letters first:** the 0.61.0 and 0.62.0 release letters (owner's ruling 3), which can then say that **no artifact changes.**

### 11.7 For the owner

1. **The placement: a second witness outside `trust/`, format 10, no artifact change.** *(Recommended.)*
2. **The rule: as the witness's, with an absent anchor a refusal, and today's way out.** *(Recommended.)*
3. **If accepted in time,** Series 2 builds it in 0.63.0, after the letters. **Otherwise it moves to 0.64.0.**

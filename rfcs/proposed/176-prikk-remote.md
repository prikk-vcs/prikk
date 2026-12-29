# RFC 176: `prikk remote`: pull and push by name

**Status.** **PROPOSED 2026-12-28 by the architect, at the owner's request.** The build is 0.74.0, and its step 1 is 0.73.0 (owner, 2026-12-29; first planned as one release, 0.73.0).
**This is a concept in concrete form, not a frozen specification** (owner, 2026-12-28: *"I do not intend to freeze the specifications of 0.73 and 0.74 with this change"*). Reviews and
measurements change it. Each change is written here, with its date.

**The scope is approved** (owner, 2026-12-29: *"Approved. Verify carefully each of them matches my fundamental philosophy. If passed, proceed on the next."*): the five steps of §12. **Changed that day:** a push that a server cannot take writes nothing there (§5); tags on `push`, K3 and a server on Windows are not in it (§13); two open questions are closed (§13).

**What it takes over.** RFC 175 §6 and §13 (accepted 2026-12-23, corrected 2026-12-24) ruled what `remote` is. Those rulings stand and are gathered here, so that one page holds the design.
Where this page is silent, RFC 175 applies.
What is **new** here is marked. Where the two differ, this one is the proposal and RFC 175 is what was accepted.

**The principle:** a secret never travels; nothing is trusted on arrival; a push never undoes anybody's work.

## 1. In short

```
prikk remote add <name> <host>:<path>      prikk remote list      prikk remote remove <name>
prikk remote pull <name> [<ref>]           prikk remote push <name> [<ref>]
prikk received adopt remotes/heads/<branch>
```

- **`pull`** takes the other side's branch: what `bundle export` there, a copy, and `bundle import --adopt` here do today.
- **`push`** gives yours. On a **server** (a repository its owner made as one, §5) the branch moves. On a **machine where somebody works** it lands beside their branch, and they take it with
  `received adopt`.
- **The connection is your own `ssh`.** Prikk links no network library, stores no password, and opens no port.
- **No format step.** Bundles, archives and repositories stay as they are.

**The word is `remote`, not `sync`:** `sync` exchanges patches that the receiver seals into blocks of its own. This brings a branch to the same blocks.

## 2. What was measured (2026-12-28, published 0.71.0; logs: `.git-exclude/logs/0.73.0-design/`)

A throwaway prototype made the *files* of a push and a pull. **Every receiver was the published 0.71.0, unchanged.**

| Question | Result |
|---|---|
| Can a delivery hold only what the other side lacks? | **Yes, with today's format.** 1,200 commits and one 5 MiB file, one day later: 7.6 MB whole, **0.36 MB** with only the missing part. Same tip, `verify` 0, with a key and without |
| What is still sent whole | every ref-state of the branch, about 290 bytes each: the importer wants the chain in the file. It is the 0.36 MB |
| A delivery to a repository that lacks more than was left out | refused before the first write; `verify` 0 there |
| Can a server with no key follow two people who both worked? | **Yes, by rule T (§5), with no change on the server.** Today the second one is refused for good, also after a merge |
| Does anything stop a push that leaves out what the server already holds? | **No.** The published receiver takes it. The next person to pull loses the other's file from branch and worktree, with no word, and `verify` says 0. Nothing is erased from the store, but the branch no longer holds it. **Hence the new rule in §5** |
| A bundle over 256 MiB | `bundle export` writes it, and `bundle import` refuses it. **So a first pull cannot be one bundle** (§4) |
| Remotes stored in `.prikk/config` (RFC 175 §6) | **does not hold.** 0.65.0, 0.70.0 and 0.71.0 refuse `bundle import` over the unknown key, and their `config set` drops it. A file of their own is ignored by all three (§7) |

## 3. The days of a user

**The first day, on a new machine:**

```
prikk setup .
prikk remote add home example.org:work/project
prikk remote pull home heads/main
```

The history arrives and is **kept beside**, because no key is trusted on arrival. The output names the signing key, says to compare it with its owner by another way, and gives the one command:
`prikk trust maintainer add --key-id … --public-key …`. The same `pull` again then makes the branch.

**The day a key is retired** (2026-12-29, 106 R4): *pull, look, then retire*. Whoever retires before pulling cannot follow the shared branch past their point. On the server the retirement is made by hand, and until then it takes what that key signs. What `pull` and `push` say to a person whose point does not reach the server's last state is for the design round.

**Every day:** `prikk remote pull home`, work, `commit`, `seal`, `prikk remote push home`. With no `<ref>`, both take the current branch and print its name.

**Both sides worked:** `push` says that the other side has work you do not hold, and names `pull`. `pull` keeps it beside and names `merge`. Then `push` goes through.

**A stop at any point:** the same command again. There is no other way to learn.

## 4. `pull`

1. The far side reads no seed and changes nothing.
2. **The receiver names the tips it holds; the far side leaves out what those reach.** The receiver checks that the result is complete before its first write, as `bundle import` does today.
3. It ends as `bundle import --adopt` ends: advanced, moved by one state of your own, nothing to adopt, or kept beside with the reason and the way on. **The same sentences,** with `remote` in them.
4. **New: a long first pull arrives in parts.** Each part ends at a real state of the branch, stays under a bound, and is adopted by itself. So:
   - no 256 MiB wall for a whole history. One state larger than the bound is still refused, and the sentence names the setting;
   - **a dropped connection keeps what has arrived,** and the next pull goes on from there;
   - memory follows the part, not the history.

   **When a part is kept beside** (no trusted key yet), the next one is not refused: it extends the first, and after the key is trusted all of it is adopted at once (run, 2026-12-29).

**A partial delivery exists only inside this conversation.** `bundle export` goes on writing whole history, so no file that looks like a backup is one that is not.

## 5. `push`

**The far side says what it is,** and the output repeats it: *a server*, or *a repository where somebody works*.

**Changed 2026-12-29: a repository is a server because its owner said so, once, when it was made; not because no key was found.** The same repository opened from another login finds no key (external architect, 106 R2), and a push would have moved the branch and written the files of a person who works there. **A server has no working files:** a push moves its branches, and the commands that work on files refuse there and say why. Without the last part, `commit` there would record the deletion of every file (run). Every other repository gets a push beside its branch.

### To a machine where somebody works

The history lands beside the branch. A push never moves a branch, or touches a file, on such a machine. The person there runs `prikk received adopt remotes/heads/main`: the same decision as
`bundle import --adopt`, over history that is already there. `merge` would make a block of its own where none is needed.

### To a server: rule T

A branch is a chain of signed states. A server cannot sign, so somebody else must sign the state that follows the server's last one. **Today only the person whose chain the server happens to hold can.**

**Rule T: whoever pushes signs one state that says *after what this server holds, comes my tip*.**

- **When your chain already holds the server's state,** nothing is signed: your own states go, as today.
- **Otherwise your tip must hold the server's tip block among its ancestors.** If it does not, **nothing is signed and nothing is sent**: *pull and merge first*.
- **The pushed state is an ordinary one.** Published 0.71.0 machines pull it, and `verify` is 0 everywhere. Your own branch does not change.
- **New: what the server's chain is, is asked at each push, and never kept.** The prototype failed on its second push because the person no longer held the state they had signed for the server.
  The server holds it and says so.
- **Two pushes at once:** the server's own lock decides. The second is told to pull.
- **Changed 2026-12-29: a push that cannot move the branch writes nothing on a server.** An import that is not adopted keeps the history beside, and on a server nobody would ever merge or remove it. Whoever pushed has the work.
- **`serve` can refuse every push** (read only), and it does so before it reads one.
- **What the server says is judged before anything is signed:** its last state is signed by a key adopted here, names this branch, is not closed, and its block is held by your branch.
- **A server that hides newer work** can make you sign after an older state. Nothing is lost: whoever holds the newer state is not moved by yours. It is the *split view* the
  [threat model](../../docs/src/reference/trust-threat-model.md) already names, and prikk still cannot detect it alone.

### New: an advance never leaves out work

**The receiver checks it too, for every adopting import, with files or by `remote`:** a delivered tip is not adopted if its block does not hold the branch's block, and every block the delivered chain had on the way. It is kept beside, with the
sentence. (The second half: 2026-12-29, 106 R1. However the parts are cut, no part that leaves work out is taken; a history that got the work back by a merge is.) The sender's check protects against a mistake; only the receiver's protects against a sender that does not ask. With `remote` it matters more, because many people push to one place.

The way on is `merge`, as for any history kept beside. **Today only a faulty or ill-willed sender whose key you adopted can make such a state,** by a file as well.

**It comes first in the build,** because it needs nothing of `remote`.

## 6. The connection (RFC 175 §6 and §13, gathered)

- **`ssh`, from an absolute entry of `PATH`; on Windows only `ssh.exe`.** The repository cannot name another program or add an option.
- **Started directly, with no shell here, in a directory whose file names no delivery chose:** `ssh -T -a -x`, forwardings cleared, and `RemoteCommand=none`, `SessionType=default`, `StdinNull=no`,
  `ForkAfterAuthentication=no`, then `-- <host> prikk remote serve --stdio`. OpenSSH 10.6 takes each of them; the oldest `ssh` that does is for the design round.
- **Port, identity and host keys are your `ssh` configuration's.** `ssh` asks you for a passphrase itself; prikk never sees one.
- **The command on the far side is a constant, and the path is sent over standard input.** There is nothing to quote and nothing to inject.
- **The host:** ASCII letters and digits and `. _ - @ : %`. No part starts with `-`; no empty user or host; at most one `%`, after an address. `[` and `]` only tell an IPv6 address from the path at `remote add`, and are not stored. Checked at `add` **and at each use**.
- **`remote add --program <path>`** where the far side does not find `prikk`: letters, digits and `/ . _ + -`, not starting with `-`, and not `.`.
- **For a server:** `prikk remote serve --stdio --only <path>` as the forced command of a key. It serves that one repository.

**What the far side sends is untrusted input,** as a file is: every length is bounded; `incoming.max-object-bytes` applies; its words are printed with control characters made visible, its standard error too;
the two sides take turns; a first line that is not the protocol's is refused with a sentence that names a login script as the likely cause.

**Who may connect is `ssh`'s question; whose work is kept is prikk's.** Everybody who can connect can read **the local branches and tags, with their whole history**, and the guide says it. **Never offered** (2026-12-29, 106 R5): `remotes/…`, pending work, and what was taken back.

## 7. What is stored

**New: a file of its own, `.prikk/remotes`,** and not `.prikk/config` (§2). One entry for each remote: name, host, path, program. No secret. It never travels in a bundle, an archive or a sync artifact.
`remote remove` deletes the entry and nothing else.

**Received history keeps its one place:** `remotes/heads/main`, whichever remote it came from. A second remote's delivery replaces it when your branch holds what it names (0.71.0), and is otherwise refused with the ways on.
A place for each remote is a larger change, and nobody has needed it.

## 8. When something stops

| When | What is left | Way on |
|---|---|---|
| before a part has arrived | one temporary file, never read, cleared by the next run | the same command |
| during the receiver's import | what a stopped `bundle import` leaves | the same command |
| after the import, before the answer | the work is done, the sender does not know | the same command: *already at this tip* |

The receiver imports a part only after its last byte has arrived and been checked. **A stopped import leaves locks on the far side.** `prikk unlock --pid <pid> --yes` (0.72.0) clears them with no terminal (run, 2026-12-29); the design round makes the sentence here print the whole command.

## 9. For another program that builds on it

- `--format json` on `remote list`, `pull` and `push`, with the shapes the imports already have, and one id for each refusal.
- **Exit 0:** your request holds now (moved, landed beside where that is the rule, or already there). A `pull` that leaves the branch where it was, though the other side has more, is exit 1; *beside* is success for a `push` to a person only (2026-12-29, 106 R6). **Exit 1:** it does not, and the output says why. **Exit 2:** the command was not understood.
- Prikk asks nothing. Only `ssh` may, on the terminal.

**Amended 2026-12-28: a forge is a user of this design too.** The owner's coming project will be similar to planeter, though its needs are not settled. planeter runs `prikk` as a command, its server holds
no key, and it brings its own connection, which is not `ssh`. So, as aims for the design round:

- **Answered 2026-12-29: planeter would use neither half of the conversation, only files.** Nothing is built for a forge; `sync have`, `build` and `accept` exist.
- **The conversation does not depend on `ssh`.** `prikk remote serve --stdio` speaks over plain input and output, so a server program can start it behind a connection of its own.
- **It takes few turns, and their number has a bound.** A forge's connection may be one request and one answer at a time.
- **Prikk judges the history; the forge judges the person:** who may read, who may push, and to which branch.
- **Prikk itself still opens no connection but `ssh`,** and holds no password.

## 10. What an older prikk does

| Case | Answer |
|---|---|
| a repository with remotes, opened by 0.65.0 to 0.71.0 | works; they do not see the remotes (measured) |
| a branch pushed by rule T, pulled as a file by 0.71.0 | works (measured) |
| a far side without `remote` | *unknown command*, exit 2; prikk here says that the far prikk is too old and names the version |
| two prikk of different protocol versions | the first line carries the version; the older side's is used, or both are named |

## 11. The controls: each must be able to fail

| Claim | The control |
|---|---|
| a push undoes nobody's work | the server holds work I lack: nothing signed, nothing sent; **and** a delivery made to leave it out: not adopted by the receiver |
| a server with no key serves a team | three people, all at once, ten rounds: equal tips, `verify` 0, and nobody makes a new repository |
| a push does not touch a person's branch or files | a far repository with a key: refs and files byte-identical |
| a pull signs nothing on the far side | a far repository whose seed is unreadable |
| only what is missing travels | bytes for one more day at 1,200 and 2,400 commits, with a large file |
| a history over the bound arrives | 300 MiB in many states: first pull, cut in the middle, and again |
| a stop has a way on | a cut at every message, on both sides, then the same command |
| no option, no shell, no program of the worktree | hosts and paths with `-`, quotes, newlines, `;`, `$( )`; an edited `.prikk/remotes`; `PATH` with `.` and an empty entry |
| a hostile far side is bounded | an endless stream, a huge length, an early close, escapes; each byte of a delivery flipped |
| only what is offered travels | a commit taken back on the far side, pending work, a received branch: the bytes that travelled are searched for each |
| a login decides nothing | a person's repository served from a session that does not find its key: branch and files byte-identical |
| a server has no files | each command that works on files refuses there; a push after it goes through |
| the near side goes away while the far side imports | the import ends, its lock is released |
| nothing is signed for a lying server | a last state by an unknown key, of another branch, closed, or not held |

**In CI without a server:** a stand-in `ssh` on `PATH` records its arguments and starts `serve` on the same machine. One job uses a real `sshd` on Linux. **Windows and macOS are measured, not assumed.**

## 12. The order of the build

1. **The ground, useful with files alone:** *an advance never leaves out work* (§5); `received adopt`.
2. **`remote add`, `list`, `remove`, and `pull`,** with parts.
3. **`push`** to a machine where somebody works.
4. **`push`** to a server: rule T.
5. **The guide, the threat model and the pages that say *prikk has no network code*,** each command run.

Each step is reviewed by itself, and **2 is usable without 3 and 4**.

## 13. Open, with the architect's leaning

| Question | Leaning |
|---|---|
| **The portable trust statement (RFC 175 K3)** | **Decided 2026-12-29: left out**, until somebody asks. It saves nothing over `trust maintainer retire` on each machine, and it adds a second kind of statement to understand. `pull` then lists no statements either |
| Does any command of today make a state that leaves out the branch's block on purpose? | **`branch create`, `close` and `reopen` make none** (run, 2026-12-29); step 1 proves it for the other commands and for histories of older prikk, before the rule is written |
| Tags | **Decided 2026-12-29: `pull <name> tags/<tag>`, and no `push` of a tag in 0.74.0.** It arrives as a received tag, and `sync adopt-tag` takes it once its history is on a branch here. Adopting a tag signs a new one, which a server with no key cannot do; that the server keeps the sender's is a design of its own, and the first thing after 0.74.0 |
| A forge that is not reached by `ssh`: how does the user's side take part? | **Closed 2026-12-29: through files, which exist.** planeter answered |
| How a repository is made a server | an option of `prikk init`; the word, a keyless repository that is used as one today, and what a prikk older than 0.74.0 does there, are for the design round |
| Small, from 106 R8 | the state signed by rule T is printed with its id; `--only` compares directories by identity; nobody waits for the end of standard error |
| Read, but not push | **Decided 2026-12-29: one option of `serve`**, set on the server only (§5) |
| The size of a part | from measurement |
| The disk: about three waits for each state of a first pull (2,400 commits: 33 s on an encrypted disk, 1.2 s in memory) | measure in step 2. If a part can be made durable in one act without changing what a stop leaves, it belongs here; else 0.75.0 |
| Creating the repository on the server | by hand, with `ssh` and `prikk init`, and the guide says how. No command that creates things on another machine |

## 14. Not in it

HTTP or any network library; a user name or password; anything on a timer; a push that moves the branch where somebody works; discovery of repositories; a background program.

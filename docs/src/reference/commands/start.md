# Commands: Start

## `setup`

```sh
prikk setup [repo-path] [--author-seed-out <path>] [--maintainer-seed-out <path>]
```

`setup` runs `init`, puts both of your keys in your key directory (made, or reused if they are already there) and trusts the maintainer key. [First Run](../../guide/first-run.md) walks through it.

### What `setup` does

- It makes the directory if it is missing. `init` does not.
- It makes the default format, 10.
- Keys already in your key directory are reused. Reusing a maintainer key says so (`reusing the maintainer key <id> from <dir>`) and does not refuse.
- Without a seed option, the keys are in your key directory and nothing needs exporting. With one, the seed goes to the path you name, and the output prints the `export PRIKK_AUTHOR_SEED_FILE=…` or `export PRIKK_MAINTAINER_SEED_FILE=…` line to set.
- A directory whose `.prikk` holds nothing yet (no key adopted, nothing committed or sealed) is finished, not refused: `setup` says so and completes it.
- Where it finds no worktree record, it writes one as `init` does: see [What `init` does](#what-init-does).

### Options of `setup`

| option | meaning | default |
|---|---|---|
| `repo-path` | the directory to make the repository in | the current directory |
| `--author-seed-out <path>` | write a new author seed to `<path>` and its key id to `<path>.key-id` | the key directory |
| `--maintainer-seed-out <path>` | the same for the maintainer seed | the key directory |

`setup` has no `--format json`.

### What `setup` refuses

Every refusal is exit `1`. The first three leave nothing behind.

| refusal | the program says (first words) | way out |
|---|---|---|
| the directory already holds a repository | `<path> already holds a repository, and …` | the sentence names the step that fits your maintainer key: `prikk trust maintainer add --key-id <id> --public-key <hex>`, or that nothing is left to adopt, or the new key to make. Or pick a different directory |
| a seed option over files that exist | `refusing to overwrite an existing file: a new seed needs both <path> and <path>.key-id to be absent` | name a path where neither file exists |
| `PRIKK_MAINTAINER_KEY_ID` holds an id of the shape `ed25519-` and 16 hex digits that is not the key's own | `key id <id> has the shape of a fingerprint …` | the same refusal and way out as [`trust maintainer add`](trust.md#what-trust-refuses) |
| a lock a killed run left | the lock's own sentence, which names `prikk unlock` | run `prikk unlock`, then `setup` again; it finishes |

### Output of `setup`

```text
initialized Prikk repository at r7/a/.prikk
trusted maintainer key: ed25519-1f3708a824f5a25a
adopted maintainer keys: 1

set these before committing:
  # author key id: ed25519-134a2341d65f93c8
  export PRIKK_AUTHOR_SEED_FILE="r7/auth.seed"
  # maintainer key id: ed25519-1f3708a824f5a25a
  export PRIKK_MAINTAINER_SEED_FILE="r7/maint.seed"

next steps:
  prikk commit -m "<message>"
  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see `prikk seal --help`
```

This is a run with both seed options. Without them the `set these before committing` block is `your keys are in <key directory>` and `every new shell finds them -- nothing to export`.

## `init`

```sh
prikk init [path] [--repository-format 8|9|10] [--format json]
```

`init` makes the `.prikk` layout in a directory that exists. It makes format 10, the default, unless you ask for 8 or 9.

### What `init` does

- **Format 10** (no flag) also writes the witness and the anchor, both empty.
- **`--repository-format 8` and `9`** make the repository an older prikk made and opens ([which](../release-compatibility.md#repository-format-transitions)). It holds the one empty file every `init` makes, `.prikk/import/journal`: an older prikk opens it and works in it, but its own `setup` over the directory says it already holds a repository.
- **An existing repository keeps its format.** The same flag over a repository of that format changes nothing.
- A killed `init`'s marker temporary is recognised for either format, and the rerun's flag decides the marker.
- Where `init` or `setup` finds no worktree record **and the repository holds nothing** (no published ref, nothing queued), it takes the active lock, looks again and writes one only if it is still missing. Beside a `branch switch` it waits and leaves the record that switch wrote.
- Over published history or a queued commit it writes no record, because the record says what the worktree holds and neither command looks. What an older `init` wrote there: [what older releases left](../release-compatibility.md#what-older-releases-left). The record itself: [The worktree's record](record.md#the-worktrees-record).
- Two `init`s at once meet at the active lock: the second waits for the first, or, with the wait off, refuses over it.

#### A lost format marker

`.prikk/FORMAT` absent or empty is one of two states, and every command says which.

- **An `init` that did not finish:** `.prikk` holds only what `init` creates, each file empty or with the bytes `init` writes there, and nothing else. The sentence names `prikk init`, which finishes it and writes the marker last.
- **A repository that lost its marker:** anything else, an unknown file included. `init` refuses and writes nothing. The sentence names `prikk format upgrade`.

`prikk format upgrade` takes the writer lock, runs the same verification, and writes the marker through a temporary file and a rename. Which format it writes is decided by what the repository holds: [Repository Format Transitions](../release-compatibility.md#repository-format-transitions). It claims no earlier number, because none can be read back; formats 6 and 7 are subsets of 8, so history and keys are not changed.

Before it writes format 10, 11 or 12, it holds the anchor to the chain and needs the witness (else the sentence of `PRIKK-TRUST-CHAIN-BROKEN`, and nothing is written). An anchor more than one record behind the chain is brought level, and the `note:` says so with the record counts (`which it brought from 1 record to 3`), naming the anchor only where it wrote it.

At format 9 it prints a `limit:` line: a format-10 repository that lost its anchor as well reads the same, and the anchor does not protect it until the run again moves it to 10. A failed verification refuses, naming a sound copy to restore (`prikk verify` cannot run without a marker). `prikk unlock` opens such a repository too, because a killed `format upgrade` leaves its lock.

### Options of `init`

| option | meaning | default |
|---|---|---|
| `path` | the directory to make the repository in | the current directory |
| `--repository-format 8\|9\|10` | the format to make. Every prikk that reads 6 or 7 reads 8 | 10 |
| `--format json` | prints `init-v1`; a refusal is a `refusal-v1` | text |

The flag is `--repository-format`, not `--format`, which on every command with a JSON form means `--format json`.

### What `init` refuses

| refusal | the program says (first words) | way out |
|---|---|---|
| a format other than 8, 9 or 10 (exit `2`) | `init --repository-format takes 8, 9 or 10, not "<n>"` | use one of the three |
| a directory that does not exist | `<path> does not exist (nothing was written); create it …` | make it, or run `prikk setup <path>`, which does |
| a format that differs from the repository's (`repository-format-mismatch`) | ``precondition not met: the repository at … is format 10, and `init --repository-format 9` does not change a repository's format: …`` | nothing is written, and a missing empty container is not recreated. Over a format below 10 it names `prikk format upgrade`. For a lower ask it says that no command moves a repository to an older format |
| another `init` at the same moment (`concurrent-init`) | ``another `prikk init` was creating <path> at the same moment; run `prikk init` again, which finishes the repository …`` | run `prikk init` again. If it fails the same way with no other `init` running, something else is changing the path |
| no marker, and not a killed `init`'s state (a repository that lost its marker) | ``integrity error: if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, the format marker is lost (.prikk/FORMAT is absent): `prikk format upgrade` verifies the repository and writes …`` | if another `init` is running, wait and run it again. If none is, `prikk format upgrade`, or restore a sound copy: see [A lost format marker](#a-lost-format-marker). No other command's lost-marker sentence names both |
| a lock a killed run left | the lock's own sentence, which names `prikk unlock` | run `prikk unlock`, then `init` again; it finishes |

### Output of `init`

```text
initialized Prikk repository at r1/a/.prikk
```

`--format json` prints `init-v1`, `{"format": N}` ([JSON](../json.md#init-v1)). Every `init` refusal is then a `refusal-v1` document with `"command": "init"`.

## `key`

```sh
prikk key generate [--out <path>] [--role author|maintainer]
prikk key public [--seed-file <path>] [--role author|maintainer]
prikk key status [path] [--role author|maintainer] [--format json]
```

`key generate` makes an Ed25519 seed, `key public` derives a public key from a seed file, and `key status` reports whether this machine can sign and with which key. `key status` reads only and signs nothing.

### What `key` does

- **`key generate` without `--out`** prints the seed (and a note to treat it as a secret: it is in your terminal scrollback), its key id, its public key and the next steps.
- **`key generate --out <path>`** writes the seed (mode 0600) and its key id to `<path>.key-id`, and never prints the seed.
- **The next steps are those of the role.** With `--role` and `--out` they are that role's. With no `--role` they are the maintainer's, and a `note:` says the same seed works as an author key. Two paths in your key directory differ: for `author.seed` the program prints `nothing -- this is your AUTHOR key, prikk finds it automatically, and an AUTHOR key needs no trust step` and no trust line; for `maintainer.seed` the steps are the maintainer's with no `export` line and another `note:`.
- **`key public`** prints the public key of a seed file. With no `--seed-file` it reads the role's own file in your key directory.
- **`key status`** names, for each role, the seed it found, whether it is usable, its key id, and its `binding` in the repository it reads. Where the key is not adopted, it prints `adopted here: …` after `binding: not-adopted`. The fields: [JSON](../json.md#key-status-v1).
- **A machine that holds an author key and no maintainer key**, when it meets a command that signs a publication, is told the first step: `prikk key generate --role maintainer --out <path>`, then the `prikk trust maintainer add` line it prints, then `PRIKK_MAINTAINER_SEED_FILE`. The sentence is the same for an author-only machine and for a maintainer who deleted both maintainer files. It is not shown when no author key is usable, or when a named `PRIKK_MAINTAINER_SEED_FILE` is the one missing.
- **The "not trusted by policy" refusal lists the adopted ids** (`adopted here: …`).

#### The route to a new key, per platform

Every message that tells a person to make a new key names one route, and it is the one that works where it is printed. The messages are the trust refusals, the last-key refusal of `retire`, the recommendation of `doctor`, the missing-seed refusal and the one of `setup`.

- **Unix:** `prikk key generate --out <path> --role maintainer` (or `author`), which writes the seed and its key-id file.
- **Windows**, where `--out` refuses: `prikk key generate`, which prints the seed, the key id and the public key. Its next steps do not recommend `--out` or name a file mode. They say to save the seed and its key-id file in the key directory (`%APPDATA%\prikk`, per-user by the platform's access rules), or elsewhere with `PRIKK_MAINTAINER_SEED_FILE` (`PRIKK_AUTHOR_SEED_FILE`) pointed at the seed. For a second maintainer key beside the one in the key directory, they say to save it elsewhere, so the current seed is not overwritten.

The command after it is the same on both platforms, with the id and the public key it printed. On Windows the missing-seed refusal names the two files: ``Create one with `prikk key generate` (save the seed it prints as <seed>, and its key id as <seed>.key-id)``.

### Options of `key`

| option | meaning | default |
|---|---|---|
| `--out <path>` (`generate`) | write the seed to `<path>` and its key id to `<path>.key-id`. Refused on Windows | print the seed |
| `--role author\|maintainer` (`generate`) | print the next steps of that role. Needs `--out` | the maintainer's steps |
| `--seed-file <path>` (`public`) | the seed to derive from | the role's file in your key directory |
| `--role author\|maintainer` (`public`, `status`) | which role's key | `public`: author. `status`: both roles |
| `path` (`status`) | the repository the `binding` is read in | the current directory; outside a repository the binding is `<not computed>` |
| `--format json` (`status`) | prints `key-status-v1` | text |

### What `key` refuses

| refusal | the program says (first words) | way out |
|---|---|---|
| `--role` without `--out` (exit `2`) | `key generate --role needs --out <path>: …` | add `--out <path>` |
| a role other than `author` or `maintainer` (exit `2`) | `key generate --role does not support "<x>" …` | use one of the two |
| `--out` over a path with a `.prikk` component (exit `2`) | `the seed output path must not be inside .prikk/ -- prikk never manages a secret's lifecycle` | name a path outside `.prikk` |
| `--out` over files that exist | `refusing to overwrite an existing file: a new seed needs both <path> and <path>.key-id to be absent` | name a path where neither exists |
| `--out` on Windows, so `--role` too | `` `--out` does not write a seed to a file on Windows -- … `` | `prikk key generate`, and save the seed by hand: [the route](#the-route-to-a-new-key-per-platform) |
| a seed file that cannot be read | `cannot read <path>: …` | name a seed file that exists |

### Output of `key`

```text
$ prikk key generate --out r2/s2 --role maintainer
wrote seed to r2/s2 (mode 0600)
key id: ed25519-d0437b099bdd6add (in r2/s2.key-id)
public key: d0437b099bdd6add2f659e873e1c3e8a62f4930ae4e5121e1582e20faff87509

next steps:
  prikk trust maintainer add --key-id ed25519-d0437b099bdd6add --public-key d0437b099bdd6add2f659e873e1c3e8a62f4930ae4e5121e1582e20faff87509
  export PRIKK_MAINTAINER_SEED_FILE="r2/s2"
```

`key public` prints one line, `public key: <64 hex digits>`. `key status --format json` prints `key-status-v1` ([JSON](../json.md#key-status-v1)).

## `config`

```sh
prikk config get <key>
prikk config set <key> <value>
prikk config unset <key>
prikk config list
```

`config` is a repository's own small settings file, `.prikk/config`. The only key is `incoming.max-object-bytes`.

### What `config` does

- The file is at `.prikk/config`, never in the worktree, so a checked-out or imported file can never set a key.
- It holds one `key = value` per line. Blank lines and `#` comments are allowed.
- `get` and `list` print the effective value and its source: `(default)` or `` `.prikk/config` ``.
- `set` validates the value, then writes the file atomically. `unset` removes the file, and the default applies again.
- **`set` rewrites the whole file and `unset` removes it, so a comment you wrote by hand is dropped without a word.** Keep notes somewhere else.
- `incoming.max-object-bytes` is the bound on one object that `bundle import`, `bundle preview` and `sync accept` read from outside. Its default, and what the command's own `--max-object-bytes` does beside it, are in [Size bounds on incoming artifacts](share.md#size-bounds-on-incoming-artifacts).
- An older prikk does not read this file. It has no effect on that prikk's behaviour, and a repository that holds one gives no error.

### Options of `config`

| option | meaning | default |
|---|---|---|
| `get <key>` | print one key's effective value and where it came from | |
| `set <key> <value>` | validate and write one key | |
| `unset <key>` | remove the key; its default applies | |
| `list` | print every known key, its effective value and its source | |

`config` has no `--format json`.

### What `config` refuses

| refusal | the program says (first words) | way out |
|---|---|---|
| a key that is not known (exit `2`) | `unknown config key: <key>` | the only key is `incoming.max-object-bytes` |
| a value that is zero | `incoming.max-object-bytes must be greater than zero, got 0` | give a positive integer |
| a value that is negative or not an integer | `incoming.max-object-bytes must be a positive integer, got "<value>"` | give a positive integer |
| a missing key, value or subcommand (exit `2`) | `config set requires a key and a value`, `config set requires a value`, `config requires a subcommand: get, set, unset, or list` | |
| a file with a key that is not known | `` `.prikk/config` line <n>: unknown key "<key>" `` | remove the line |
| a file that sets a key twice | `` `.prikk/config` line <n>: key "<key>" is set more than once `` | remove one line |
| a file with an invalid value | `` `.prikk/config`: incoming.max-object-bytes must be greater than zero, got 0 `` (or the integer sentence) | correct the value |

A bad file never falls back to the default: the command that reads it refuses.

### Output of `config`

```text
$ prikk config get incoming.max-object-bytes
incoming.max-object-bytes = 268435456 (default)
$ prikk config set incoming.max-object-bytes 1048576
incoming.max-object-bytes = 1048576
$ prikk config unset incoming.max-object-bytes
incoming.max-object-bytes unset (default restored)
```

`list` prints one such line per key. After a `set`, `get` and `list` end the line with `` (`.prikk/config`) ``.

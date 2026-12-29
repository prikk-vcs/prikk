# Commands: Start

## `setup`

- **`setup` reusing a maintainer key says so** (`reusing the maintainer key <id> from <dir>`) and does not refuse.

## `init`

**`prikk init [path] [--repository-format 8|9|10] [--format json]`.** Without the flag `init` makes format 10; **`--repository-format 8` and `9` make the repository an older prikk made and opens** ([which](../release-compatibility.md#repository-format-transitions)), **with the one empty file every `init` makes since 0.70.0, `.prikk/import/journal`**: an older prikk opens it and works in it, but its own `setup` over the directory says it already holds a repository. **Only 8, 9 and 10** (every prikk that reads 6 or 7 reads 8): any other value is a usage error (exit 2) naming the three. **Format 10's `init` also writes the witness and the anchor, both empty.** **The flag is `--repository-format`, not `--format`**, which on every command with a JSON form means `--format json` (`init --format json` prints `init-v1`, `{"format": N}`, and makes a refusal a `refusal-v1`). **An existing repository keeps its format**: the same flag is a no-op over an existing repository; **a different one is refused (exit 1, `refusal-v1` `repository-format-mismatch`) before anything is written** (a missing empty container is not even recreated), naming the repository's format and, for a higher number over a lower one, `prikk format upgrade`; for a lower one over a higher, that no command moves a repository to an older format. `setup` makes the default format, 10. A killed `init`'s marker temporary is recognised for either format, and the rerun's flag decides the marker.

**A lost format marker.** `.prikk/FORMAT` absent or empty is one of two states, and every command says which. An **`init` that did not
finish** (`.prikk` holds only what `init` creates, each file empty or with the bytes `init` writes there, and nothing else): the sentence names
`prikk init`, which finishes it and writes the marker last. A **repository that lost its marker** (anything else, an unknown file included):
`init` refuses and writes nothing, and the sentence names `prikk format upgrade`, which takes the writer lock, runs the same verification, and
writes the marker through a temporary file and a rename: **format 12 where the chain's anchor (`.prikk/anchor/trust.container`) is there and the log of work taken back is there or the chain holds the record that retires an AUTHOR key; format 11 where the anchor is there and the chain holds the record that moves a retired key's point earlier; format 10 where the anchor is there,
whatever it holds, and format 9 where it is not** (a record only format 11 or only format 12 holds proves the format, so the chain decides). **Two `init`s started at once** in one directory can leave a loser: when it met a
name the other had just made, or an entry the other had just renamed, it exits `1` and says so (`another `prikk init` was creating <path> at the same moment; run `prikk init`
again, which finishes the repository (if it fails the same way with no other `prikk init` running, something else is changing <path>)`; under `init --format json` it is a `refusal-v1` document with `"command": "init"` and `"refusal": "concurrent-init"`,
as every `init` refusal is); a rerun of `init` finishes the repository. A loser that finds no marker over a state that is not a killed `init`'s says both branches:
*if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, the format marker is
lost* (and the way out above). No other command's lost-marker sentence says this. It claims no earlier number, because none can be read back; formats 6 and 7 are subsets of 8,
so history and keys are not changed. Before it writes 10, 11 or 12 the anchor is held to the chain and the witness must be there (else
`PRIKK-TRUST-CHAIN-BROKEN`'s sentence, nothing written), and an anchor more than one record behind the chain is brought level, which the `note:` says with the record counts (*it brought from 1 record to 3*), naming the anchor only where it wrote it. At 9 it
prints a `limit:` line: a format-10 repository that lost its anchor as well reads the same, and the anchor no longer protects it until
the run again moves it to 10. A failed verification refuses, naming a sound copy to restore
(`prikk verify` cannot run without a marker). `prikk unlock` opens such a repository too, because a killed `format upgrade` leaves its lock.

Where `init` or `setup` finds no worktree record **and the repository holds nothing** (no published ref, nothing queued), it takes the
active lock, looks again and writes one only if it is still missing: beside a `branch switch` it waits and leaves the record that
switch wrote. Over published history or a queued commit it writes none, since the record says what the worktree holds and neither command
looks (an older `init` wrote one there: [what older releases left](../release-compatibility.md#what-older-releases-left)).
Over a lock a killed run left, both refuse naming `prikk unlock`, and the same command finishes after it.
Two `init`s at once meet at that lock too: the second waits for the first, or, with the wait off, refuses over it.

## `key`

- **A machine that holds an author key and no maintainer key**, when it meets a command that signs a publication, is told the first step: `prikk key generate --role maintainer --out <path>`, then the `prikk trust maintainer add` line it prints, then `PRIKK_MAINTAINER_SEED_FILE`. The sentence is the same for an author-only machine and for a maintainer who deleted both maintainer files, and it is not shown when no author key is usable or when a named `PRIKK_MAINTAINER_SEED_FILE` is the one missing.
- **The "not trusted by policy" refusal lists the adopted ids** (`adopted here: …`), and `key status` prints `adopted here: …` after `binding: not-adopted`.
- **`key generate --out <path> --role author|maintainer`** prints the next steps of that role (`--role` needs `--out`, and `--out` refuses on Windows, *`--out` does not write a seed to a file on Windows*, so `--role` does too; the ROADMAP row "`key generate --role` on Windows" is a candidate, unscheduled); with no `--role` it prints the maintainer's steps and a `note:` that the same seed works as an author key.
- **The new-key route, per platform (0.68.0).** Every message that tells a person to make a new key (the trust refusals, `retire`'s last-key refusal, `doctor`'s recommendation, the missing-seed refusal, `setup`'s) names one route, and it is the one that works where it is printed. **Unix:** `prikk key generate --out <path> --role maintainer` (or `author`), which writes the seed and its key-id file. **Windows**, where `--out` refuses: `prikk key generate`, which prints the seed, the key id and the public key; its next steps do not recommend `--out` or name a file mode, and say to save the seed and its key-id file in the key directory (`%APPDATA%\prikk`, per-user by the platform's access rules), or elsewhere with `PRIKK_MAINTAINER_SEED_FILE` (`PRIKK_AUTHOR_SEED_FILE`) pointed at the seed, and, for a second maintainer key beside the one in the key directory, to save it elsewhere so the current seed is not overwritten. The command after it is the same on both platforms, with the id and the public key it printed. The missing-seed refusal names the two places on Windows: ``Create one with `prikk key generate` (save the seed it prints as <seed>, and its key id as <seed>.key-id)``.

## `config`

**`prikk config`** is a repository's own small, durable settings file at `.prikk/config` — never in
the worktree, so a checked-out or imported file can never set one. One `key = value` per line; blank
lines and `#` comments are allowed. An unknown key, a duplicate key, or an invalid value (zero,
negative, non-integer) each refuse, naming the line, never a silent fall back to the default. The
only key today is `incoming.max-object-bytes`. `get`/`list` print the effective value and its source
(`(default)` or `` `.prikk/config` ``); `set` validates then writes atomically; `unset` restores the
default. **`set` rewrites the whole file and `unset` removes it, so a comment you wrote by hand — which
the format allows — is dropped without a word:** keep notes somewhere else. An older `prikk` build simply does not read this file — it has no effect on that build's
own behavior, and no error results from a repository holding one.

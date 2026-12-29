# Reading a Point

A **point** is a place in history: a ref (`heads/main`, `tags/v1`, `remotes/heads/main`) or a bare block
id, 64 lowercase hex characters, as `prikk log` prints it. Any block the repository holds is a point,
including an older block on a branch and a block only received history reaches. Reading a point adopts
nothing and trusts nothing (RFC 157).

## `prikk tree` — the files at a point

```sh
prikk tree [path] [--ref <ref|block-id>] [--prefix <p>] [--format json]
```

`tree` lists every file present at the point, in canonical path order (byte order of the path). There
are no directory entries: prikk records paths, not directories, so a directory is just the shared
leading components of the paths under it.

```text
tree repository: /path/to/repo/.prikk
ref: heads/main
target block: 7c1e…
entries: 3
  100755 text 18 run.sh
  100644 binary 240128 src/big.bin
  100644 text 1834 src/main.rs
```

Each line is the file's mode (octal), its encoding, its exact size in bytes, and its path. With a block id
the header reads `block: <id>` instead of `ref: <name>`.

- **Encoding.** `text` or `binary`, by the same classification `checkout --patch-plan --format json
  --content-path` reports. A file is text when it was committed as text.
- **The mode is one number, shown two ways.** The prose prints it octal, as `ls -l` and `git ls-tree` do
  (`100644`, `100755`); the JSON prints the same number in decimal, as `checkout` already reports it
  (`33188`, `33261`). `100644` octal *is* `33188` decimal — the two forms never disagree:

  | file | prose | JSON `mode` |
  |---|---|---|
  | an ordinary file | `100644` | `33188` |
  | an executable | `100755` | `33261` |

  **On Windows, expect `100644` for files committed there.** Windows has no executable bit, so prikk
  cannot observe one: a file first committed on Windows is recorded `100644`, and committing on Windows
  never changes a mode that history already records. That is a platform limit, not lost data. History
  committed on Linux or macOS still carries `100755` for its executables, and `tree` shows every recorded
  mode on every platform, so a Windows reader of that history sees `100755` where it was recorded. See
  [Platform Support](../reference/platform-support.md).
- **Size** is exact: a text file's content is reconstructed by replay, and its length is counted, not
  estimated.
- **`--prefix <p>`** keeps the paths at or under `p`, by whole path components: `--prefix src/` (or `src`)
  lists `src/main.rs` and never `srcx/a.txt` or `src.rs` (the prose header gains a `prefix: <p>` line). The point's state is whole-tree either way, but a file
  is read only when it is listed (below), so a prefix shortens the reads as well as the output.
- **Without `--ref`** it lists the current branch. In a fresh repository whose branch has never been
  sealed, that is an empty listing with exit `0` — and naming that same branch explicitly with `--ref`
  answers exactly the same way, since the current branch is never absent, published or not. An explicit
  `--ref` naming any *other* absent name refuses with `ref <name> does not exist in this repository`.
- **A received ref** (`remotes/…`) lists like any other.
- **Cost.** One replay of the point, anchored at its nearest checkpoint, like `checkout --patch-plan`, and it
  **holds one file at a time**. A file's size is in the record that holds its bytes (a binary file's
  declared size; a text file's is counted), so `tree` reads each file it lists, validates it as every read
  does, measures it and lets it go: peak memory is about the largest listed file, not the whole tree (a
  130-block history with 130 MiB of files: 11 MB; `--prefix` over nothing reads no file).
  It still reads every listed file, so a damaged one among them is found by the listing (below).

### `--format json`: `tree-listing-v1`

```json
{
  "schema_version": "tree-listing-v1",
  "point": "heads/main",
  "target_block_id": "7c1e…",
  "prefix": "src/",
  "entries": [
    {"path": "src/big.bin", "kind": "file", "encoding": "binary", "mode": 33188, "size": 240128, "content_id": "9f02…"},
    {"path": "src/main.rs", "kind": "file", "encoding": "text", "mode": 33188, "size": 1834}
  ]
}
```

- `point` is the point exactly as given; `target_block_id` is the block it resolved to, so a consumer can
  cache by block. For an unpublished current branch it is `null`, with no entries.
- `prefix` is `--prefix` exactly as given, or `null`.
- `kind` is `file`. (`symlink` is in the schema and never produced: replay applies no symlink operation, so a
  history holding one fails the whole call rather than listing part of the tree.)
- `mode` is the full file mode, the same number `checkout` reports (`33188` is `100644`, `33261` is
  `100755`).
- **`content_id` is present only for a binary file**: its stored blob id. A text file never has one, even
  when a checkpoint happens to store its content, so a listing does not change with checkpoint cadence.
  Treat it as a cache hint, not as a way to fetch content.

## `prikk cat` — one file's bytes at a point

```sh
prikk cat --path <p> [--ref <ref|block-id>] [--output <file> [--force]] [--max-bytes <N>] [--format json]
```

`cat` writes the file's bytes at the point — text and binary alike — to stdout, or to `--output`. It is the
one command whose job is bytes: `diff` never prints binary content, and `checkout --content-path` reports
text inside a plan.

```sh
prikk cat --path src/main.rs                      # to stdout
prikk cat --path src/big.bin --output ./big.bin   # to a file
prikk cat --path src/main.rs --ref <block-id>     # at an older block
```

- **All or nothing.** The content is resolved in full before one byte is written. A failure anywhere —
  an unsupported operation, damage, a bound — writes nothing at all.
- **`--max-bytes <N>`** refuses content larger than N, naming the size and the bound, and writes nothing,
  not even a partial file. **Read exactly what it promises:**
  - **It bounds what is written — exactly, and all or nothing.** When it refuses, nothing reaches stdout and
    no file is created or replaced.
  - **It does not bound memory.** `cat` reads the one file it prints (and the few files a block after the
    point's checkpoint changes), not the whole tree -- a 2-byte file in a 130 MiB tree reads 1.5 MB, not
    130.5 MB -- but that file is already in memory when the bound is compared, so `--max-bytes` does not lower
    it. A caller bounding hostile input gets a bound on the output, not on the process.
  A memory bound would need the read to stream, and `cat` does not stream.
- **`--output <file>`** refuses an existing file unless you pass `--force` (`bundle export`'s own rule), and
  refuses any path inside `.prikk/`. The write goes to a temporary file beside the destination and is
  renamed into place, so a failed or interrupted write leaves the destination untouched rather than half
  written.
- **`--output` applies the recorded mode**, as `extract` does and through the same function: a file
  prikk recorded as executable (0755) is written executable, any other file as 0644, whether the destination
  is new or replaced with `--force` (the replaced file's old mode is not kept). Only those two modes exist in
  history prikk accepts, and only they are ever applied: a setuid, setgid or sticky bit is never taken from
  content. Where there is no POSIX mode (Windows) nothing is applied and the file is written with the
  platform's default, which is what `extract` does there too. Writing to stdout has no mode.
- **Binary content never reaches a terminal.** With stdout on a terminal, a binary file refuses and names
  `--output`; nothing is written. History from someone else must not be able to drive your terminal by
  being printed. Text goes to a terminal with its control characters made visible (an escape sequence is shown as `\u{1b}`, as `log` shows a message), so a file cannot rewrite your screen; `checkout` writes the file itself. Redirecting or
  piping stdout is not a terminal, and `--output` is a file, so `prikk cat --path src/big.bin > big.bin` writes the bytes.
- **A path that is not a file at that point** — never existed, deleted by then, or a directory prefix like
  `src` — refuses with `path <p> does not exist at <point>`.

### `--format json`: `path-content-v1`

```json
{
  "schema_version": "path-content-v1",
  "point": "heads/main",
  "target_block_id": "7c1e…",
  "path": "src/big.bin", "kind": "file", "encoding": "binary", "mode": 33188, "size": 240128,
  "content_id": "9f02…"
}
```

**No bytes.** The fields are the same as one `tree-listing-v1` entry, computed by the same code, so a
consumer can decide between rendering inline and downloading — and show a size — before fetching anything.

## When `tree` and `cat` refuse

- An absent ref (never the current branch, which is never absent, published or not), a block id the
  repository does not hold, or an id naming another kind of object: the point resolver's preconditions,
  exit `1` — see [Commands](../reference/commands.md).
- A `--ref` value that is neither a ref name nor a block id, or a `--prefix` that is not a
  repository-relative path: usage, exit `2`.
- An operation replay does not support, anywhere in the history: the whole call fails, and nothing is
  listed.
- Damage the store reports where the answer needs it: `integrity error`, and nothing is listed or written -- no
  entry is listed as unavailable and no partial listing is printed (RFC 157 §5a).
- **A damaged checkpoint copy of a file is not that, where the history still holds the file.** A checkpoint is a
  shortcut; the history is the record. **A read that needs a damaged copy replays the whole history instead and
  warns** (*the snapshot of Block … failed validation (…); this report replayed the whole history instead -- run
  `prikk verify`*). It fails only where the history cannot supply the file either, as when the damaged blob is
  one the history's own replay reads. A read needs a copy when it prints the file (`cat`), lists it (`tree`), or
  when a block after the checkpoint edits, replaces, renames or deletes it. **A read that never needs the
  damaged file succeeds, without a warning. A checkpoint whose manifest does not validate (a damaged manifest, a blob
  it names that is not stored, a state root that does not recompute) is used by no read: each replays the whole
  history and warns. `prikk verify` finds the damage in every case.

`cat` refuses the same things, plus a path that is not a file at the point, a `--max-bytes` bound the content
exceeds, an existing `--output` without `--force`, an `--output` inside `.prikk/`, and binary content to a
terminal.

### `cat --format json` refusals: `refusal-v1`

Under `--format json`, every refusal `cat` exits `1` for (never a usage error, exit `2`) writes one
`refusal-v1` document to **stdout**, the document `extract` prints with `"command": "cat"`; stderr's text and
the exit code are unchanged. `refusal` is one of these ten stable ids; `extract` uses all but `path-not-found`,
with the same meaning:

| `refusal` | when |
|---|---|
| `not-a-repository` | no repository at the path |
| `point-not-found` | an absent ref, a block id the repository does not hold, an object that is not a block, or an unpublished current branch (it has no Block to read; `extract` gives the same id for the same condition) |
| `path-not-found` | the point resolves, and the path is not a file there: never existed, deleted by then, or a directory prefix |
| `over-max-bytes` | the content is above `--max-bytes` |
| `destination-exists` | `--output` names an existing file and `--force` was not given |
| `destination-inside-repository` | `--output` is inside `.prikk/` |
| `outside-version-rule` | a path holding a character this version of `prikk` refuses (a control, bidirectional-control, invisible-format, line- or paragraph-separator, or noncharacter code point) that a newer one may have written |
| `unsupported-repository-format` | the `.prikk/FORMAT` marker holds a number this prikk does not read |
| `damaged-repository` | a missing or damaged object, an unresolvable current branch, or a `.prikk/FORMAT` marker that is lost or is not a number (`not-a-repository` is only a directory with no `.prikk`) |
| `io-failure` | a real I/O or resource failure |

The document has six fields, in this order: `schema_version`, `command`, `refusal`, `reason`, `message` and `details`.
`reason` is always `null`. `message` is the text of the error on stderr, and is not promised. `details` is always
written: `null`, except for `over-max-bytes`, where it is `{"size": 2, "max_bytes": 1}`, the size of the content and
the bound. Binary content to a terminal is a text-mode refusal only and has no id: it exists
when bytes would be written, and `--format json` never writes bytes.

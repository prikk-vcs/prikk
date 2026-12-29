# Paths

What a repository path may be, what the writers refuse, and how prikk writes the files of a worktree safely. A repository path is a name inside the repository, not a host path. The checks are the same on every platform, so a repository made on Linux can be checked out on Windows. What a stored path may not contain is the [decode table](#the-decode-table); what holds across releases for stored objects is the Format Stability Contract in [Release and Compatibility](release-compatibility.md#format-stability-contract).

## Core Caveats

- **Two paths are one name when they have the same canonical caseless key**: `NFD(fold(NFD(path)))`, with full Unicode case folding. A case-insensitive or normalizing file system makes them one file, so they must not both exist.
- **The check is strict on purpose.** `straße` and `strasse` collide, and so do `É` and `é`, `ẞ` and `ss`, an NFC and an NFD spelling of one name, and `K` and the Kelvin sign (U+212A). Refusing more is the safe direction, and a later Unicode version can make two names collide that did not.
- **The key is asked wherever prikk protects the disk:** `seal`, `extract`, every checkout (`checkout --patch-materialize*`, `--snapshot-materialize` and `branch switch`, before any write) and the first-component rule for `.prikk`, which refuses `.pri` + U+212A + `k` as the metadata directory. A reader of stored history asks for no collision check ([the decode table](#the-decode-table)).
- **A collision is refused at `seal`, not at `commit`.** `commit` records a pair such as `Aa.txt` and `aa.txt` in the queue; `seal` derives the state root over all live paths and refuses, naming both: *invalid name: case-insensitive path collision involving: Aa.txt and aa.txt; the two are one name once Unicode case folding and normalization are applied, so a case-insensitive or normalizing file system would make them one file*. Nothing enters sealed history. Remove or rename one file, `commit` again, and `seal`: the queue then ends with one of the two ([Troubleshooting](../guide/troubleshooting.md)).
- **`verify` judges a sealed block's integrity, not the collision rule of the moment.** It re-derives a block's state root without the collision rule, so a later Unicode version can never turn valid sealed history into a state-root failure. A sealed tip whose paths collide under this version's rule is a warning, exit `0`, and `extract`, `checkout` and `branch switch` refuse to write it: the row in the [Integrity](integrity-recovery.md#doctor-issue-catalog) catalog has the way out.

## Repository Path Shape

A repository path is a validated string that is:

- non-empty, relative to the repository root, and slash-separated;
- valid UTF-8, with none of the characters of [the decode table](#the-decode-table);
- made of non-empty components, and not targeting the top-level `.prikk` metadata directory;
- free of the forms under [Rejected Path Forms](#rejected-path-forms).

**Repository format 8 and later admit non-ASCII names.** A repository of format 6 or 7 refuses to author one: *non-ASCII repository paths need repository format 8, and this repository is format 7; run `prikk format upgrade` to move it to format 10 …*. A new repository is format 10; `init --repository-format 8` makes a format-8 one ([Release and Compatibility](release-compatibility.md#repository-format-transitions) says which release made which). The store joins a path to the repository root only after validation.

## Rejected Path Forms

The validator rejects:

- empty paths, absolute paths (a leading `/`), backslashes and colons;
- any character in the decode table: control characters (`0x00`-`0x1F`, `0x7F`, `0x80`-`0x9F`), noncharacters, line and paragraph separators, bidirectional controls and invisible format characters, **ZWJ (U+200D) and ZWNJ (U+200C) included**;
- empty components, `.` and `..` components, and a component that ends in a space or a dot;
- a component over 255 bytes, and a path over 1024 bytes ([Length Caps](#length-caps));
- `.prikk` as the first component, judged by the canonical caseless key (so `.PRIKK` too);
- a Windows reserved basename: `CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`, and the superscript forms `COM¹ COM² COM³ LPT¹ LPT² LPT³`, which Windows reserves in every directory;
- in a path set, a duplicate path and a collision under the canonical caseless key.

The reserved-name check matches the basename before the first `.`, whatever the case, and does not include `COM0` or `LPT0`. The names are an explicit list, so the rule is the same in every Unicode version. It is not a complete Windows path policy.

The `.prikk` rule applies to the first component only. A `.prikk` below another directory is another repository's own directory: `commit` skips it and names it ([a nested repository](commands/record.md#a-nested-repository-is-skipped-and-named)).

`commit` of a name that breaks a rule stops with `error: invalid name: …` and writes nothing:

```text
error: invalid name: backslashes are not allowed in repository paths
error: invalid name: colon characters are not allowed in repository paths
error: invalid name: Windows reserved path component is not allowed: con.txt
error: invalid name: path components must not end with space or dot
error: invalid name: control characters are not allowed in repository paths
error: invalid name: worktree path is not valid UTF-8: <name>
error: invalid name: repository path exceeds 1024 bytes (1211 bytes)
```

A name that targets the `.prikk` directory is refused with *error: invalid name: repository paths must not target the .prikk metadata directory*.

`worktree-status` counts such a file under `unsupported paths:` and `refused paths:`.

### Length Caps

- **255 bytes per component:** POSIX `NAME_MAX`, counted in UTF-8 bytes. NTFS counts 255 UTF-16 code units, and a string never has more UTF-16 units than UTF-8 bytes, so a component under 255 bytes is under NTFS's limit too. There is no second, UTF-16 limit, because it could never fail.
- **1024 bytes in all:** macOS's `PATH_MAX`, the strictest of the hard limits on the three platforms (Linux has 4096). A path this validator accepts can be written on Linux and macOS whatever the depth of the worktree root.

**This is no guarantee against Windows' legacy `MAX_PATH` (260).** It depends on the depth of the worktree root, and no length that is relative to the repository can close it.

### The decode table

What a stored or delivered path may **not** contain is an explicit list in prikk's own code, frozen at repository format 8 and the same for every binary that reads the history. Neither the Unicode data nor a library is asked at decode, because the Unicode data does not hold still: the invisible format characters (`General_Category=Cf`) grew from 131 code points in Unicode 3.2 to 170 in 16.0, so a newer prikk could refuse history an older one accepted. The table can grow **only with a format bump**: loosening it later is possible, tightening it is not.

| class | members |
|---|---|
| controls | U+0000-001F, U+007F, U+0080-009F |
| noncharacters | U+FDD0-FDEF, and U+xFFFE and U+xFFFF of every plane |
| line and paragraph separators | U+2028, U+2029 |
| bidirectional controls | U+061C, U+200E, U+200F, U+202A-202E, U+2066-2069 |
| invisible format characters | U+00AD (soft hyphen), U+200B-200D (zero width space, **ZWNJ, ZWJ**), U+2060-2064, U+FEFF, U+FFF9-FFFB, the Tags block U+E0000-E007F |

A path with one of these is outside what this version accepts, and is not damage. Every reader says so and names the character; `verify` and `doctor` do not call the repository damaged ([Commands](commands.md#a-path-this-version-does-not-accept)). Unassigned code points are accepted.

**ZWJ and ZWNJ are refused on purpose, and that has a cost.** ZWNJ spells Persian and some Indic scripts correctly, and ZWJ forms many emoji sequences, so a file named in those scripts or with such an emoji is refused. Both are invisible: `report` and `re` + ZWJ + `port` would be two paths that look the same. Admitting them later is a format change that loosens the table.

### NFC is checked where a name is authored

`commit` refuses a name that is not in Unicode normalization form C (NFC), naming it and its NFC spelling, and it refuses an NFC and an NFD spelling of one name found side by side. It never rewrites a name. The messages and `worktree-status`'s report are under [Names that are not ASCII](commands/record.md#names-that-are-not-ascii). On Linux and Windows the two spellings are two real files, and silently normalizing would drop one at every commit. On macOS (APFS keeps the form and compares canonically) an NFD name another tool made must be renamed to NFC first.

**Decoding does not ask for NFC.** The normalization tables grow with Unicode versions: a name with a code point that is unassigned in one version can be NFC there and not in a later one. If decode asked too, a newer prikk could refuse history an older one wrote. So the NFC check runs only where a name is authored, which is a stated exception to the rule that encode and decode refuse the same paths. Both spellings of one visible name are valid stored history. The collision checks above, which may tighten across Unicode versions, are the job of the writers that protect the disk.

### Unicode paths, by platform and command

What each command does with a non-ASCII name (`A` accepts, `R` refuses). The Linux rows run in CI on the file system the runner has. The macOS and Windows jobs run the same tests, and a row that needs a file system able to hold two names that differ only by case or form skips there and says why.

| name, on disk | `commit` | `seal` | `extract` / `checkout` | import into format 8 | import into format 6 or 7 |
|---|---|---|---|---|---|
| NFC `é` (Linux, macOS APFS, Windows NTFS) | A, stored as given | A | written as given | A | R, names `prikk format upgrade` (`archive import` and `sync accept` name the path too) |
| NFD `e` + U+0301 | R, names it and its NFC spelling | never recorded | n/a | accepted if the artifact has it (decoding never asks for NFC) | R |
| NFC and NFD of one visible name side by side (Linux, Windows) | R, names both | n/a | n/a | n/a | n/a |
| `straße` beside `STRASSE`, `École` beside `école` | A (`commit` has no collision rule) | R, names both paths | R, before the first write | not judged at import (judged at `seal` and when files are written) | R (a non-ASCII path) |
| `COM¹.txt`, `con.txt` | R (reserved) | R | R | R | R |
| a control, bidirectional control, noncharacter or listed invisible character (ZWJ, ZWNJ included) | R, the character written `\u{..}` | R | R | R | R |
| an unassigned code point | A | A | A | A | R |

## Snapshot Manifest Paths

A snapshot manifest decodes its path bytes as UTF-8, parses each path as a repository path, and then checks the order and the collisions. Entries must be sorted by path. A duplicate path and a case-insensitive collision are rejected. The entries also carry length-framed content bytes. The path check does not look at file content; it decides where the content may be represented or written.

## Materialization Safety

Every command that writes files into the worktree uses one materializer and the checks below: the `checkout` modes, `branch switch`, `merge`, `sync seal`, and `bundle import --adopt` and `archive import --adopt`, which print `materialized into the worktree` when they move the current branch. `checkout --snapshot-materialize` writes only from a validated snapshot manifest; `checkout --patch-materialize` writes the patch replay result.

For each file, the materializer:

- joins the validated path to the repository root and checks that the result starts with the repository root;
- checks each existing parent with symlink-aware metadata, and refuses a symlink parent or a parent that is not a directory;
- checks an existing target the same way, and refuses a symlink or anything that is not a file;
- leaves a file unchanged when its bytes and executable bit already match, and sets the bit only where the old one is the worktree record's or the current branch's;
- refuses to overwrite a file with different bytes, or with an executable bit of your own;
- keeps the other permission bits of a file it rewrites or re-modes (a `0600` file is never made `0644`), and does not touch a file it keeps;
- writes a new file through the atomic file-write helper;
- never removes an extra file during ordinary materialization; and
- refuses, before its first write, a checkout that would leave a file the worktree was last written with (with no record, one of the current branch's) that the ref does not have ([a checkout leaves no file of another tree behind](commands/read.md#a-checkout-leaves-no-file-of-another-tree-behind)).

Every conflict is found before the first write, and `checkout` names each path and the reason ([a refused checkout writes nothing](commands/read.md#a-refused-checkout-writes-nothing)):

```text
error: precondition not met: refusing to materialize: 1 path(s) in the way: d/f.txt (a parent directory is a symlink); move them aside, or commit them on their own branch, and run the checkout again (nothing was written)
```

**This is not complete protection against a symlink escape.** The containment check is lexical, not a canonical real path, and parent and target are checked before the write, not by `openat` with `O_NOFOLLOW`. A process that changes the worktree between the check and the write is outside the guarantee. Another prikk writer is not such a process: both materializers hold the active lock from before their plan to the end of the run ([Locking](concurrency-locking.md#active-session-locking)). An editor, a build or a shell is such a process, because the lock does not hold them.

## Deletion Safety

Deletion is a separate opt-in:

```text
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

It removes only files that the replayed patch chain removed with a `DeleteNode`. Before it removes one, it checks the target with symlink-aware metadata, refuses a symlink or a non-regular target, and requires the current bytes to match the old blob of the deleted file. A target that is already absent is counted apart. A file that is not tracked is never deleted, and there is no general checkout pruning. The plan and its refusals are at [the deletion plan](commands/read.md#deletion-the-plan).

## Worktree Authoring Safety

`prikk commit` enumerates the regular files of the worktree, skips the top-level `.prikk/` directory, and validates each path as a repository path. It:

- refuses a symlink (*worktree symlink authoring is out of scope*; the full line is `error: precondition not met: <name>: worktree symlink authoring is out of scope`) and any entry that is not a regular file;
- refuses a path that is not UTF-8, before it can become a repository path;
- refuses a non-ASCII name in a repository of format 6 or 7, naming `prikk format upgrade`, and a name that is not in NFC, naming its NFC spelling;
- normalizes the file mode to the modes prikk supports; and
- refuses a published baseline that holds only a snapshot as the authority for the identity of what is recorded.

Authoring does not infer renames. A move is a deletion and a creation, unless `prikk mv` declared it, which records a `RenamePath` ([declared move](../guide/recording.md#declared-move-and-rename-authoring)).

## Ref and Tag Name Safety

`prikk branch create`, `prikk tag create`, and the first `seal` of a branch (the moment that publishes a ref with no published state) refuse a new ref name that folds, by ASCII case, to an existing name other than itself: *invalid name: case-insensitive ref-name collision involving: heads/main*. A pointer update to an already published ref does not run the check again.

A branch (`heads/…`) and a tag (`tags/…`) are compared only within their own namespace, and the `heads/` and `tags/` prefixes are case-sensitive. `heads/Main` collides with `heads/main`; `tags/Main` beside `heads/main` does not.

Ref names have no non-ASCII restriction: a branch named `café` is accepted. The fold is ASCII only, so an NFC and an NFD spelling of one name are **not** seen as colliding, and both can exist as two refs.

## Maintainer Trust Key Id Safety

A maintainer key id is a field in a trust record, not a file name. Three checks still apply to it:

- the id holds only ASCII letters, digits, `-` and `_`;
- the id is not a Windows reserved device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`), whatever the host system, by the same check as a repository path;
- the id does not differ from an adopted id only in case: *invalid name: case-insensitive maintainer key id collision involving: \<id\>*. An id that was removed from the adopted set does not reserve its case-folded name.

Adding an id again with the same key is confirmed and changes nothing. An id stays bound to the first key it was adopted with, also after `trust maintainer remove`, so a different key under that id is refused: [Keys already bound to an id](commands/trust.md#keys-already-bound-to-an-id) and [What `trust` refuses](commands/trust.md#what-trust-refuses).

## Not Promised

Not built: Unicode-aware collision comparison of ref names and key ids, symlink authoring and symlink materialization, Git path compatibility, path-policy configuration, general checkout pruning, and a materializer that holds against a concurrent change of the worktree. The checks are strict on purpose, so that any later path policy starts from a conservative baseline.

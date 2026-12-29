# Archive Format

An archive is one file. This page is its byte layout, which `prikk archive export`, `prikk archive verify` and `prikk archive import` all use; the commands are on [Commands: Share with others](commands/share.md#archive). What an export carries and leaves out is at [`archive export`](commands/share.md#archive-export).

`archive import` checks the whole file first, section by section against the manifest's checksums, and then reads it again to write. **Every read after the check is tied to the section the check matched:** the bytes are hashed as they are read and compared with the manifest's checksum for that section (a record read by seeking, with the checksum its own record carried when the section was indexed). A file that changed in between is refused, naming the section, and the import cuts itself back.

One older release wrote archives that its own `archive verify` and `archive import` refused: see [what older releases left](release-compatibility.md#what-older-releases-left).

## Shape

```
PREPO001 (8 bytes, the whole file's own magic)
section 1
section 2
...
section N
manifest
end trailer (56 bytes, fixed)
```

Every section streams forward, in chunks of 64 KiB, from one file on disk to the output. Every integer in the file is big-endian. A reader finds the manifest without scanning: seek to `length - 56`, read the end trailer, then seek to the manifest's offset.

## One section per carried file

| field | bytes | notes |
|---|---:|---|
| magic | 8 | always `PRPOSEC1` |
| kind | 2 | a fixed numeric code (below), never a carried path |
| `body_len` | 8 | known from a stat before any body byte is read |
| body | `body_len` | the bytes of one source file (an object container: the frames that travel, in file order, each verbatim), or the sound prefix of a resolved family |
| checksum | 32 | SHA-256 of `magic ‖ kind ‖ body_len ‖ body`, **after** the body, so the encoder never needs the whole body in hand before it writes the header |

**An object-container section classifies its own frames as the live store does.** A complete frame (a full header and its full claimed body) that fails its own checksum is damage: `archive verify` names it and `archive import` refuses it. An *incomplete* frame is named and never refused on, because a backup of a repository that only warns about it must still restore. It is a crash tail in the source's own live container, or bytes that a later write added. They are carried verbatim where the export does not filter.

**The overrun case.** A frame whose checksum fails is still incomplete, not damage, when a later sound frame starts inside the byte range its own header claimed. That happens when the first frame was torn by a crash in the middle of an append and a later write finished past it. The live store reads its own container the same way. The same bytes get the same outcome whether a crash or a hand wrote them.

### Section kinds

| code | kind | content |
|---:|---|---|
| 0 | Patch container | verbatim, the live slot's bytes (object containers never compact: always slot `a`) |
| 1 | Block container | verbatim |
| 2 | RefState container | verbatim |
| 3 | Tag container | verbatim |
| 4 | Attestation container | verbatim |
| 5 | Blob container | verbatim |
| 6 | RecognitionClaim container | verbatim |
| 7 | Ref log | verbatim, slot `a` (never compacted) |
| 8 | Ref pointer index | **resolved** content only: no slot letter, no generation log |
| 9 | Received index | **resolved** content only |
| 10 | Trust policy | **resolved** content only; carried as an inert record, never adopted on import |
| 11 | Maintainer keys | verbatim; carried as an inert record, never adopted on import |
| 12 | Author keys | verbatim; recorded on import, a conflict refused and named |

An export writes each kind in the table once, in this order.

**An object container's section holds the frames of the objects the repository reaches**, each frame verbatim, in file order. Of two records of one block or ref-state it holds the later, the one `prikk verify` judges. What nothing reaches is left out, and `archive export` says how many ([`archive export`](commands/share.md#archive-export)). The filter applies only when the walk of what the repository reaches finished. Where it could not finish, every frame is carried. A blob that the old content of a delete names does not stop the walk: that content is a statement replay checks, and after text edits no blob holds it. The layout does not change with the filter.

**Damage travels verbatim, where the walk cannot finish:** in an object container, the ref log, the maintainer record or the author-key material. The archive is a faithful copy, damage included, and `archive verify` names it; the export is not refused. **A slotted family that cannot be resolved** (an ambiguous lost generation log, or interior damage in the resolved content) **refuses the whole export before anything is written**, with the `doctor` and `verify` text for that state.

## The manifest

Written once, after every section, so that every section's checksum is known:

| field | bytes |
|---|---:|
| magic | 8 (`PRPOMAN1`) |
| `repository_format` | 4 |
| `tool_version_len` | 2 |
| `tool_version` | `tool_version_len` |
| `section_count` | 8 |
| entries | `50 × section_count` |

Each entry is `kind(2) ‖ offset(8) ‖ length(8) ‖ checksum(32)`: the offset of the section's magic, the section's `body_len`, and its own trailing checksum, so that a verifier checks every section's structure without decoding the section headers. `length` is not the whole span: a section occupies `18 + length + 32` bytes, and the next one starts there.

## The end trailer

Fixed at 56 bytes, always the last 56 of the file: `magic(8, "PRPOEND1") ‖ manifest_offset(8) ‖ manifest_length(8) ‖ manifest_checksum(32)`.

`manifest_checksum` is the SHA-256 of the manifest body (`magic ‖ repository_format ‖ tool_version_len ‖ tool_version ‖ section_count ‖ entries`). The manifest cannot checksum itself in its own body, so the checksum is in the trailer, written last. A flipped byte inside the manifest, in `repository_format` for one, is then caught.

## `archive verify`

It reads the end trailer and the manifest first (seek, never scan), then checks:

- **The manifest's checksum**, before any of its fields is read as anything but raw bytes. A mismatch refuses the whole archive by name: *archive manifest failed its own checksum -- refusing the whole archive*.
- **The manifest's `repository_format`** is a number this build reads: 6, 7 or 8, the numbers an export writes. Another number is refused by name (*archive declares repository format 9, which this build does not know how to read; … this is not damage -- refusing the whole archive*): another prikk may have written it.
- **Structure.** Every section's checksum matches the manifest's; every kind in the table is present exactly once (an unknown, duplicated or missing kind refuses before any body is read); and the declared layout reaches exactly the real length of the file.
- **Reference closure**, in two passes over the seven object sections. The first collects the id of every carried object (32 bytes each, never the object's bytes). The second streams again and checks every reference that a block, patch, tag, attestation, ref-state or recognition claim makes against that set, naming any that is absent. It also decodes the operations of every carried patch. A path that this version's rule refuses is judged once reachability is known: reached, it refuses the archive; reached by nothing, it is held, not refused ([`archive verify`](commands/share.md#archive-verify)). Any other decode failure refuses at once.
- **The signatures**, on the objects and on the `RefUpdate` records of the ref log, against the archive's own carried author-key and maintainer material (small, decoded once into memory, never the local repository's). A signature by a carried key that fails to verify is damage: it is named and refuses the whole archive. This is the one case the check catches: a tamperer who left the key in place and altered the signed bytes.

Every signature on every carried object and on every `RefUpdate` has exactly one outcome:

| outcome | meaning |
|---|---|
| checked | its key is carried and it verifies |
| unresolvable | its key is carried and it does not verify: damage |
| not checked | named, one line for each signature, with the object, the key and why |

Not checked are: a maintainer signature by a key the archive does not carry (removed, or never adopted here: trust is the receiver's); an author signature whose key material the archive does not carry; and a signature in the role CI or AUDIT, which `archive verify` does not judge. A signature that is not checked is never damage and never changes whether the archive is consistent. An object signed by an adopted key and by another that was removed before the archive was made counts one checked and names the other.

The report shows *signatures checked: N, not checked: M*, in text and in `--format json`. `signatures.checked`, `signatures.not_checked_count` and the length of `signatures.unresolvable` add up to every signature the archive carries, and `not_checked_count` is the length of `not_checked`.

The real check happens after import, against the **receiving** repository's own adopted set: `prikk verify` there names each signature's outcome. Stripping or swapping the carried key section therefore proves nothing either way. `archive verify` answers whether the archive is internally consistent with itself, never whether to trust it.

A signature's `created_at` (no signature covers it, and every prikk writes 0) is not judged: `archive verify` says nothing of it, and `archive import` writes 0 there, in the objects and the ref log.

The report says *internally consistent*, never *trusted*. The note that says so is printed, in text and in `--format json`, only when the archive is consistent: a damaged archive gets its damage lines and the error, and no note beside them. The status of each carried maintainer key in the repository `archive verify` runs from is reported only ([`archive verify`](commands/share.md#archive-verify)). `archive verify` writes nothing on any exit path: no scratch file and no scratch directory.

`repository_format` is the **sending** repository's format. After the check above it matters in one way: `archive import` refuses an archive that declares 8 or later when the receiving repository is format 6 or 7, before the journal or any write, naming `prikk format upgrade`, because a format-8 repository may hold non-ASCII paths that format 6 and 7 cannot. It also refuses, before any write, an archive that carries a non-ASCII path whatever number it declares. Otherwise `archive import` writes the **receiving** repository's own format, never the carried number.

**The archive of a repository of format 9, 10, 11 or 12 declares 8.** Those formats add only the trust chain, its anchor, one more kind of chain record and, at 12, the log of work taken back and the record that retires an author key, and none of them travels. A receiver that knows format 8 imports it ([Release and Compatibility](release-compatibility.md)). The two trust sections (kinds 10 and 11) are an inert record of the keys the source adopted and are never adopted on import. **From a repository with a trust chain they carry the adopted set the chain derives** (one policy snapshot and the key material of every key the repository bound), not the stale root epoch, and the chain itself is not carried.

## Carry-forward

A later version of the format keeps reading `PREPO001`: the build that introduces the next version must still read a `PREPO001` file written by the last build before it.

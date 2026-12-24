# Release 0.70.0 preparation: what the external review found (handoff)

**LIVE, 2026-12-24. It holds the tag.** No tag, nothing published, no push. Report: `.git-exclude/review-request/release-0.70.0-prep-fix-5-report.md`. Two parts of 60 to 90 minutes, each its own commits.

The reviewer flipped one bit at every byte of a delivery and ran the import and then `verify`. None of us had. All of §1 to §3 was run again by the architect on `84174bf5`. Scripts: `.git-exclude/review-request/reply-100-kit/` (each makes its own HOME). The reply: `.git-exclude/upstream/external-architect/receive/100-reply-the-0-70-0-candidate-d59e5b32/README.md`, §2.1, §2.3, §2.4.

## Part 1

### 1. An object that nothing in the delivery reaches is stored

One flipped bit in a patch the receiver already holds makes it another object. No block names it, its signature is wrong, and the import stores it: exit 0, *advanced*, and `verify` is 1 for good. No command removes it. **A plain `bundle import` does it in every release from 0.60.0** (`hand-orphan.sh`).

**Ruling:** a delivery that carries an object its own ref does not reach is refused before the first write.
- In `validate_bundle_closure`, so `bundle verify`, `preview`, a plain import and an adopting one all say it. One sentence: the object, that nothing in the bundle names it, that the file is damaged or was not made by `prikk bundle export`, and to ask for it again. An id, if this family of refusals has one.
- **What a ref reaches:** list every kind of reference from the format, not from memory (the ref-state chain, a tag and its block, attestations, parents, a merge's baseline, patches, blobs, a checkpoint and the blobs it names). Where the walk meets an object that is not carried and is held here, it goes on through that one.
- **No honest bundle may be refused.** Test with real exports: a branch and a tag, with a merge, a checkpoint, an attestation, each with and without `--with-ref-log`, and a bundle from each of 0.60.0 to 0.69.0 (the binaries are under `~/.pgtmp/rel-*`). **If one is refused, stop and report.**

### 2. `verify` judges a record that a later one has replaced

A ref-state is stored first from a damaged file (its signature unusable), then from the good file. **The good signature is merged, as RFC 156 says** (*objects gaining signatures: 1*; `arch-b-merge.sh`). But `verify` judges trust on **every stored record** of the id, so the old one fails it for good. The reply reads this as the stored copy winning; it does not.

**Ruling:** `verify` and `doctor` judge the trust of the **latest record** of an id, as every reader does and as `collapse_to_latest_record` already does for the seal list.
- Nothing is lost by it: the later record holds every signature of the earlier one. **Hold that with a test:** a bad signature under an adopted key in the first record is still reported after a merge.
- The same for a Block. Look at `archive verify` and `archive export` of such a repository.
- A repository that is in this state today then passes `verify` with no command. Test it on one made by 0.69.0.

### 3. A block or ref-state with no maintainer signature is refused by `bundle import`

It can never count for anyone, and today a plain import of it leaves `verify` at 1 with a way out that cannot work (*adopt the key that signed it*).

**Ruling:** refused before the first write, plain and adopting. **Stop and report instead** if any release can export one, or if more than a few of our own tests rest on such a bundle. Then only the words change: `verify` names `prikk received remove <ref>` for an unsigned record under `remotes/`.

### 4. The measure of part 1

`probe67.py` with `--adopt` and with a plain import, on the new build: **no case with exit 0 and `verify` 1.** Then the same sweep over an archive (`archive import`, and `--adopt`), which nobody has made. **Report what the archive sweep finds; do not fix it.** Keep a small form of the bundle sweep as a test: one flipped bit in each object's payload and in each signature.

CHANGELOG: 1, 2 and 3 are *Fixed* entries (0.60.0 to 0.69.0 have them), in the words a user meets. ROADMAP is mine.

## Part 2

### 5. The same import again does not finish, where the delivery edits a file

Stopped while it writes the files, at 5 of 106 points the import run again names a file as *modified* that the stopped run itself wrote. The user changed nothing. `prikk branch switch heads/main` alone finishes it (`hand-stopped-edit.sh`).

**Ruling:** the import uses the switch's own test here, not a second one: a file that already holds the bytes of the state being written is not a change. A file the user changed is kept, as now. My sweep missed it because its delivery only created files; **the kill sweep gets a delivery that edits, deletes and creates.**

### 6. Words that name a way that does not work

Walk each to its end after the change (`hand-keyless-ways.sh`; the reply's §2.3 and §2.4).
- *restore or move aside any of these that you changed*: moving a **tracked** file aside makes the switch refuse (*missing*). Say what works for each kind.
- A delivery that closes the current branch, with no key here: the sentence names `branch create`, which needs a key.
- A tag bundle with `--adopt` and no key: the sentence names `--with-ref-log`, which the export refuses for a tag.
- After a *not adopted* for the worktree's sake, the note says that `verify` reports the history until a key is adopted. The key is adopted and `verify` says nothing.
- A file or link where the delivery needs a directory: *i/o error: Not a directory*. Name the path and the way on.

### The candidate

15 gates, the release build's sha256, the whole smoke (a section for 1, 2, 3 and 5, with damaged fixtures kept), the book check. The CHANGELOG date stays.

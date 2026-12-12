# Release 0.67.0: words the external review asks for before the tag (candidate fix 1)

**LIVE, 2026-12-12.** Within the owner's authorization of the preparation (2026-12-12). About 60 minutes. **Words only: no code.** Report: append
`## Candidate fix 1` to `.git-exclude/review-request/release-0.67.0-prep-series-report.md`.

Source: external reply 084 (`.git-exclude/upstream/external-architect/receive/084-reply-the-0-67-0-candidate-7eb8efd6/README.md`, §2.2, §3.1, §3.3) and my
reading with my runs (`.git-exclude/reviewed/external-084-reply-reading-v1.md`; logs `.git-exclude/logs/release-0.67.0-prep/arch-084-*`).

## W1: a store that already holds a signature with `created_at` not 0 (084 §3.1)

**Measured** (`arch-084-poisoned-store-x3-all.txt`, script beside it): 0.66.0 `sync accept`s an exchange artifact whose signatures carry `created_at` 7
(accepting is enough; nothing sealed). On 0.67.0 that repository's `verify` and `doctor` exit 0 and `archive export` exits 0, but `archive verify` of the
archive exits 1 with `signature-created-at-not-zero`, and `archive import --adopt` of it into an empty repository exits 1. **0.66.0 verifies that archive
and restores it** (exit 0; `verify` 0 afterwards on both binaries). A bundle of a branch that reaches the object is refused alike (084 §3.1 and the `s3b`
test's `source(tag, 7)`; the dev team may confirm with its own fixture).

Say so, once each, in its place:
1. **CHANGELOG `### Upgrading`**, one bullet: a repository that received such a signature through 0.66.0 or older still holds it, and 0.67.0 refuses the
   archives it makes, and bundles of a branch that reaches it, with this id; `verify` and `doctor` do not find it, and no command of 0.67.0 changes it; a
   0.66.0 binary still verifies and restores such an archive; upgrade before you accept the next delivery.
2. **The Security entry's last sentence** points to that bullet (it now ends at *still holds it*).
3. **`troubleshooting.md`** under the `created_at` heading: where the archive or bundle is your own repository's, asking again gives the same file; say
   what the bullet says and point to release compatibility. Keep the existing case (a delivery from someone else).
4. **`release-compatibility.md`**, *A received signature with a time in it*: add the export consequence and the 0.66.0 restore.

No promise of 0.68.0 in the pages (rule 3: the ROADMAP schedules). Every sentence you add is run on the candidate's build and on the published 0.66.0.

## W2: the departure plan entry's *Affected* (084 §2.2)

The `### Fixed — a departure plan could read two trust states` entry says *read from the source (the window is held open only by a test hook no shipped
build has)*. **It is measured now:** probe58 (084's kit) on the published 0.66.0, format 10: `remove --plan-only` printed *removing K stops nothing
verifying* at 42 frozen states (21 for each trust change); format 8: 16 of 520; the candidate 0 on both (`arch-084-probe58-*.txt`). Say "measured on 0.66.0
(format 8 and 10); 0.61.0 to 0.65.0 read from the source".

## W3: what `archive verify`'s counts count (084 §3.3)

`docs/src/reference/archive-format.md` lines ~136–143 say the report shows *both counts … so a reader never has to guess whether 0 of 16 or 16 of 16
signatures were actually checked*. **Measured untrue** (`arch-084-archive-counts.txt`): a Block and a RefState signed by A and by K, K removed, the
archive carries no key for K: *signatures checked: 10, not checked: 0*; the repository's own `verify` names K's two as `unverifiable`.
Read `check_signatures` (`archive/verify.rs`) and say what the unit is (one verdict per envelope and role, `MAINTAINER` and `AUTHOR`; what is not looked
at), and drop the guess sentence. If `json.md` or `commands.md` repeat the claim, the same there. **No change to what is counted** (0.68.0).

## The commit and its checks

- Commits as you see fit (one per W is fine), then **re-date** the CHANGELOG heading to the day this lands, as the last commit.
- On the last commit, the tree untouched: `prikk-release-policy`'s tests; the 15 gates with `exit $?`; the quote sweep (no new hit); a release build in an
  empty target directory. **Its sha256 must be `6a5345da…`** (no compiled file changes): then the smoke and the memory results carry over; say so, and
  do not rerun them. If it differs, stop and report.
- Commit locally on `origin/main`; never push.

**Not the team's:** pushing, CI, the rehearsal, any letter, the tag.

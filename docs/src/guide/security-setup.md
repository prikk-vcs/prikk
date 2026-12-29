# Security and Signing Setup

This guide describes the current operator setup for Prikk signing and repository-local maintainer
trust. For the full security model, see the [trust and threat model](../reference/trust-threat-model.md).
For verification diagnostics after setup, see
[integrity and recovery diagnostics](../reference/integrity-recovery.md). For the physical trust-store
paths, see [repository layout and authority](../reference/repository-layout.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Key input is a seed **file** per role — a path you name, or the role's file in your key
  directory — and intentionally minimal. `prikk key status` reports what is in effect.
- Seeds are secret key material. Prikk does not store, encrypt, rotate, revoke, expire, or back up
  private keys — `prikk key generate --out` writes one, once, to a path you name, and never reads it
  back or manages it afterward (on Windows, where `--out` refuses, `prikk key generate` prints the seed and says where to save it); see [First Run](first-run.md).
- `prikk key generate` draws a fresh seed from the OS CSPRNG; `prikk key public` derives a
  public key from a seed you already hold; `prikk setup` composes both roles plus
  `trust maintainer add` into one command. You may also bring your own matched seed/public-key pair.
- Maintainer trust is repository-local, held as a set of adopted MAINTAINER keys with `required = 1`
  (any one adopted key's signature suffices), and enforces trust-on-first-use per key id.
- AUTHOR signatures are real Ed25519 signatures, and there is **no AUTHOR trust policy**: no list of
  adopted author keys, and nothing to adopt one into. A patch signed by an author key this repository
  has never seen commits, seals, and passes `verify` — verified by doing it, not inferred.
- **An author key can be retired in one repository of format 12. No other repository learns of it, and an archive does not carry it. prikk has no revocation that reaches other repositories, no rotation and no expiry for author keys** ([Retiring an AUTHOR Key](../reference/trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12)). Format 12 is made by `prikk format upgrade --to 12`, which makes every prikk older than 0.72.0 refuse the repository, with no way back. `prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]` is for a lost or stolen machine: work under the key that is not on one of your branches then reads `retired` beside `sound`, and `commit` and `rollback-draft` refuse to sign with it here. The repositories of your other machines, and of the people you sent work to, keep calling the key's work `sound` until they run it. It is *from now* (work on your branches stays `sound`), and it has no undo. [Working on More Than One Machine](more-than-one-machine.md#4-when-a-machine-is-lost) walks it. The key is still not an authority: it is a name for who wrote a patch, and a retirement is how a repository stops vouching for the name.
- What *is* enforced for AUTHOR keys is **one key id, one public key**. Committing under a key id the
  repository has already recorded, with different key material, is refused (`prikk trust author list` shows every key this repository has recorded, and
  [Working on More Than One Machine](more-than-one-machine.md#3-check-an-author-out-of-band) is how to compare one with the author's own):

  ```
  error: integrity error: author key_id alice already has a different recorded public key (…); one
  key_id binds to one public key -- this looks like a key-rotation attempt, which is not supported and
  is indistinguishable from impersonation
  ```

  A delivery (`bundle import`, `bundle preview`, `archive import --adopt`) that carries such a key is refused with the same words after `error: precondition not met:` (0.71.0; its `refusal-v1` id is `author-key-conflict`).

  When the id is the shared legacy id `author` (a seed with no key-id file; see
  [First Run](first-run.md#a-seed-with-no-key-id-file)), the refusal says that instead. It explains that history signed under `author` by another key cannot enter
  this repository, and names the route: sign new history under a distinct id, from a key made by
  `prikk key generate --out` (on Windows: `prikk key generate`, saved by hand) or with `PRIKK_AUTHOR_KEY_ID`.

  That is an impersonation guard, not a trust decision: it stops one identity being silently reused by
  a different key, and says nothing about whether that identity is *trusted*. `verify` reports
  `unverifiable author signatures: 0` when every author signature checks out against the material
  recorded for its key id.
- MAINTAINER key revocation exists (`prikk trust maintainer remove`); **it is judged against all history**: everything the removed key signed
  stops verifying (`prikk verify` fails, naming it; what only closed branches reach is noted as set aside) until the key is added back with its original public key (`prikk trust maintainer add`),
  which restores it (a key that was retired under another id is not added back; `add`, `rotate --to` and `trust apply` of such a key are refused while another id holds it adopted, exit `1`). The commands that build on history (`seal`, `merge`, `branch create`, `tag create`, an adopting import) refuse
  to build on what the removed key signed. **A MAINTAINER key can also be retired from a recorded point, or rotated to a new key** (a repository of format 9 to 12: `prikk trust maintainer retire` and `rotate`,
  each one record; `retire` and `remove` take `--plan-only`, to print what would stop verifying first): what the key signed up to the point keeps verifying and what it signs after does not
  (see [the trust threat model](../reference/trust-threat-model.md)). There is no hardware
  signing, remote trust, sync trust, hosted identity, multi-maintainer threshold policy, or a stable migration policy for the repository format or the trust policy (there is no stability
  guarantee before 1.0). **Moving to another machine, and losing one, are in [Working on More Than One Machine](more-than-one-machine.md):** a key per machine, adopting the second machine's
  MAINTAINER key, retiring or rotating a lost one, and what an AUTHOR key that is lost can and cannot do.

## Current Signing Roles

Prikk currently uses role-bound Ed25519 signatures.

AUTHOR signing is used for Patch envelopes produced by commit and rollback-draft authoring paths. The
AUTHOR signature identifies the key used by the authoring path, but it is not checked against a
repository-wide AUTHOR trust store.

MAINTAINER signing is used for publication objects. Seal signs Block, RefState, and RefUpdate
envelopes with the configured MAINTAINER signer and verifies that signer against the repository-local
maintainer trust policy before publishing.

The signature preimage binds the signature algorithm, object type, object id, signer role, and key id.

## Current Key Inputs

The CLI reads each role's **seed from a file**, in exactly two places and no third:

1. `PRIKK_AUTHOR_SEED_FILE` / `PRIKK_MAINTAINER_SEED_FILE`, if set — a path;
2. otherwise `<key directory>/author.seed` / `<key directory>/maintainer.seed`.

The key directory is `$XDG_CONFIG_HOME/prikk` (else `$HOME/.config/prikk`) on Unix and
`%APPDATA%\prikk` on Windows. The key id recorded in signatures is resolved in one place, in this
order:
1. `PRIKK_AUTHOR_KEY_ID` / `PRIKK_MAINTAINER_KEY_ID`, if set;
2. the key-id file beside the seed: `author.key-id` / `maintainer.key-id` in the key directory, or
   `<seed path>.key-id`, which `prikk setup` and `prikk key generate --out` write when they create a
   seed (the id is `ed25519-` and the first 16 hex characters of the public key);
3. otherwise the legacy role word, `author` / `maintainer`, for a seed with no key-id file.

A key-id file must hold the id derived from its seed; otherwise signing is refused.

**A seed never travels through the environment.** An environment variable is readable by every child
process, survives in shell profiles long after the key changed, and lands in process listings — none
of which is true of a file the operator places. `PRIKK_AUTHOR_SEED` and `PRIKK_MAINTAINER_SEED` are not
read, and one left in a profile is ignored. `prikk key status` says which key will actually sign here,
without a signing attempt.

Each seed file holds a 32-byte Ed25519 secret seed as 64 hex characters. A missing file, a file
readable by group or others (Unix), an empty key id, wrong-length seed hex, and non-hex bytes all fail
closed before signing.

`prikk key public --role maintainer` derives the matching public key directly — see
[First Run](first-run.md). Nothing computes it automatically; deriving it is a separate, explicit
step.

## Can I Sign Here?

`prikk key status` answers that question without signing anything, and without printing a seed:

```text
prikk key status [path] [--role author|maintainer] [--format json]
```

It reports, per role, which of the two inputs above is in effect (`source`), the file it resolves to,
whether that file is usable and if not why (`reason` — missing, an override that names a file which is
not there, readable by group or others, undecodable, or `key-id-file-mismatch` for a key-id file that
does not belong to its seed, with the file and both ids named), the key id and where it came from
(`key_id_source`: `environment`, `key-file` or `default`), and how that key id relates to
what this repository has already recorded (`binding`): `unrecorded`, `matches`, `mismatch`, or — for
MAINTAINER — `not-adopted`.

Three more fields: the public key (`public_key`, absent when the seed cannot be read); whether this repository retired the AUTHOR key (`retired`: a line `retired: yes, in this repository` in the text, a boolean in JSON, `null` for a maintainer key and where there is no repository); and the temporary files a `setup` or `key generate` that stopped left beside the key (`temporary_files`; the text prints a `temporary file:` line for each). No prikk command deletes key material, so those files are yours to look at and remove.

It answers the same question `commit` and `seal` answer when they refuse, from the same computation, so
a `usable: true` here is a prediction of what the signing path will do rather than a second opinion,
with one exception: for an AUTHOR key this repository retired, `usable` stays `true` and `retired` says that `commit` and `rollback-draft` will refuse.
**Not-ready is an answer, not a failure**: every state above exits `0`. A non-zero exit is reserved for
a repository that cannot be read at all.

```sh
prikk key status --role author --format json
```

`--format json` emits a `key-status-v1` document and is the form front-ends should read; it carries
public material only.

### A repository that has no maintainer key

A repository made by `prikk init` (not `prikk setup`) has no maintainer key of its own, and that is a supported state, not a fault: it is how a forge, a mirror or a build
machine follows a branch. Since 0.70.0 it can do that with `prikk bundle import --adopt` of a bundle the sender made with `--with-ref-log`, which publishes the sender's own signed
records and **signs nothing here** ([Following One Branch From a Shared Place](shared-branch.md)). What it cannot do is what a maintainer key signs: for example `seal`, `merge`,
`ref complete`, `branch create`, `branch close`, `branch reopen`, `tag create` and an adopting import of a bundle **without** records. `commit` needs an AUTHOR key, not a maintainer key, and works here. When one of those is the way on, the sentence you are given says who runs it
(someone who holds a maintainer key) or, where nothing here can, says so. To be told which side of this you are on, `prikk key status --role maintainer` reports whether a key is usable here, and `prikk trust maintainer list` which keys are adopted.

## Maintainer Trust Store Setup

The current commands for repository-local MAINTAINER trust are:

```text
prikk trust maintainer add --key-id ID --public-key HEX
prikk trust maintainer remove --key-id ID   # everything the key signed stops verifying until it is added back
```

`ID` must be the key id the MAINTAINER signer signs under, which `prikk key status --role maintainer`
reports. If `ID` is already adopted with a different public key, `add` is refused; so is a `ID` that
was *removed* with `remove` and is offered a different public key (the refusal says the id is not
currently adopted but stays bound to its first key). Adopting under another local id would not help,
because the id travels in every signature: the other maintainer must sign under a distinct id. **A public
key is adopted under one key id, ever:** `add` of a key the trust record has bound to another id (adopted,
retired or removed now) is refused naming that id, with `refusal-v1` id `maintainer-key-bound-to-another-id`.
An adopted key signs as its id; a retired key is not adopted again, so a new key (`prikk key generate --out
<path> --role maintainer`; on Windows `prikk key generate`, saved as it prints) is adopted under its own id; a removed key is added back as its own id, and what
it signed verifies again, unless its key was retired under another id: then it is not added back. `HEX`
must be the lowercase 64-hex-character Ed25519 public key that matches the MAINTAINER seed file.
`add --format json` prints a `trust-add-v1` document, or a `refusal-v1` document for these two
refusals ([Command Surface](../reference/commands.md)).

`add` writes the trusted public key and adds it to the repository's adopted-key set, with `required = 1`
continuing to mean any one adopted key's signature suffices. Adopting a key id already in the set with
the same public key succeeds idempotently; adopting it again with a different public key is refused.
This refusal is Prikk's trust-on-first-use enforcement: the first public key seen for a key id is the
one trusted for that id, permanently, even after removal — `remove` takes a key id out of the adopted
set, but re-adding the same id later with a *different* public key is still refused. There is no
remote trust distribution.

## Minimal Local Workflow

The shortest path is one command — see [First Run](first-run.md) for the full walkthrough and output:

```sh
prikk setup ./sample-repo
```

`setup` runs `init`, generates an AUTHOR and a MAINTAINER seed in your key directory, and adopts the
MAINTAINER key; there is nothing to export. If you would rather bring your own matched
seed/public-key pair instead of a generated one, or understand each step separately, the same result
composed by hand:

```sh
mkdir sample-repo && prikk init ./sample-repo   # init does not create the directory

export PRIKK_AUTHOR_KEY_ID="author-key-id"
export PRIKK_AUTHOR_SEED_FILE="$AUTHOR_SEED_FILE"
export PRIKK_MAINTAINER_KEY_ID="maintainer-key-id"
export PRIKK_MAINTAINER_SEED_FILE="$MAINTAINER_SEED_FILE"

(cd ./sample-repo && prikk trust maintainer add \
  --key-id "$PRIKK_MAINTAINER_KEY_ID" \
  --public-key "$MAINTAINER_PUBLIC_KEY_64_HEX")

echo "hello prikk" > ./sample-repo/readme.txt
(cd ./sample-repo && prikk commit -m "genesis")
(cd ./sample-repo && prikk seal --allow-no-audit)
(cd ./sample-repo && prikk verify)
```

`AUTHOR_SEED_FILE` and `MAINTAINER_SEED_FILE` are paths to mode-`0600` seed files you supply, and
`MAINTAINER_PUBLIC_KEY_64_HEX` a value you supply — `prikk key generate --out <path>` (on Windows `prikk key generate`, saved by hand) and
`prikk key public --seed-file <path>` produce them if you do not already have your own. Leave both
`_FILE` variables unset to use the key directory, which is what `prikk setup` writes.

The MAINTAINER seed and public key above must be matched private/public halves of one Ed25519 keypair.
If they do not match, seal fails because the configured signer is not trusted by the repository-local
policy.

## Seed Handling Warnings

Any seed or key values published in Prikk's README, quick start, docs, tests, review packages, or issue
comments are public examples. They are compromised by publication and must never be used for real
signing.

Do not commit real seeds, paste them into issues, store them in shell history, print them in CI logs,
or put them in release artifacts. Prikk does not provide a secret-storage boundary; the
operator owns secret generation, storage, backup, rotation, and destruction outside Prikk.

## Failure and Diagnostic Hints

A missing AUTHOR seed file prevents commands that need AUTHOR signing from creating signed Patch
envelopes; the refusal names the path it looked for and the command that creates it.

A missing MAINTAINER seed file prevents seal from creating signed publication objects, the same way.

A seed file that group or others can read is refused before signing, naming the mode and the `chmod`
that fixes it.

Malformed seed hex is rejected before signing. Empty key ids and unsafe key ids are rejected by shared
signature validation.

An untrusted MAINTAINER signer prevents seal from publishing. A repository with publication objects
that do not verify against the local trust policy reports publication-trust issues through `verify` and
`doctor`. **One case is information, not a failure:** history that only a `remotes/` ref reaches and whose every MAINTAINER signature is by a key you have not adopted is reported as `received history signed by <key>, which this repository has not adopted, is not verified` (exit `0` when it is the only finding); anything a local branch or tag reaches stays a failure.

The current CLI wording is human diagnostic output, not a stable machine-readable key-management
contract.

## What Prikk Does Not Do With Keys

There is no credential helper, by design: `key generate --out` writes a seed once, where you name it (on Windows you save what `key generate` prints),
and Prikk manages nothing after that. Everything else Prikk does not do with keys — a keychain,
passphrases, hardware signing, thresholds, remote trust —
is listed once, in [Current State](../reference/current-state.md). What an author key can and cannot have done to it is in [Retiring an AUTHOR Key](../reference/trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12).

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| AUTHOR and MAINTAINER production signing use real Ed25519 signatures. | [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs), [`maintainer_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/maintainer_signing.rs), [DC-10](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-10-ROLLBACK-DRAFT-SIGNING.md), [DC-11](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-11-MAINTAINER-TRUST-STORE.md) |
| Signature preimages bind algorithm, object type, object id, signer role, and key id. | [`signature.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-object/src/signature.rs), [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs), [`maintainer_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/maintainer_signing.rs) |
| The CLI reads AUTHOR and MAINTAINER key material from a seed file, the one an environment variable names or else the one in the key directory (which `prikk setup` writes), and expects 64-hex secret seeds. | [`key_material.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/key_material.rs), [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs), [`maintainer_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/maintainer_signing.rs) |
| Prikk exposes `trust maintainer add`, key generation (`key generate`), and public-key derivation (`key public`) (RFC 135). | [`key.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/key.rs), [`commands.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/commands.rs), [DC-30](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-30-KEY-MANAGEMENT-SIGNING-SETUP-GUIDE.md) |
| The maintainer trust store is repository-local: a set of adopted MAINTAINER keys with `required = 1`. | [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [DC-11](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-11-MAINTAINER-TRUST-STORE.md), [trust and threat model](../reference/trust-threat-model.md) |
| Seal verifies the configured MAINTAINER signer against local trust before publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs) |
| Verify checks publication trust for Block, RefState, and RefUpdate objects against local MAINTAINER trust. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [integrity and recovery diagnostics](../reference/integrity-recovery.md) |
| Current AUTHOR signatures are not checked against a repository-wide AUTHOR trust policy. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`rollback_verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/rollback/verify.rs), [trust and threat model](../reference/trust-threat-model.md) |

## Provenance

This guide describes prikk 0.72.0.

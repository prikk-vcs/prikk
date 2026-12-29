# Security and Signing

This page is for setting up signing and the repository-local maintainer trust, and for knowing what prikk enforces. What a signature proves
and what it does not: [Trust and Threats](../reference/trust-threat-model.md). What `verify` and `doctor` report after setup: [Integrity](../reference/integrity-recovery.md).
Where the trust files live: [Repository Layout](../reference/repository-layout.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Seeds are secret key material, kept as files. Prikk does not store, encrypt, rotate, revoke, expire or back up a seed. `prikk key generate --out`
  writes one, once, to a path you name, and never reads it back or manages it. On Windows, where `--out` refuses, `prikk key generate` prints the seed and
  says where to save it ([First Run](first-run.md#where-your-keys-live)).
- Maintainer trust is repository-local: a set of adopted maintainer keys, of which any one signature suffices. The first public key seen for a key id is the one
  trusted for it. Whoever can write `.prikk` controls that trust ([Trust and Threats](../reference/trust-threat-model.md#core-caveats)).
- There is no author trust policy: no list of adopted author keys, and nothing to adopt one into. A patch signed by an author key this repository has never seen
  commits, seals and passes `verify`. What is enforced is **one key id, one public key**. Committing under a key id this repository has recorded, with different key
  material, is refused:

  ```
  error: integrity error: author key_id alice already has a different recorded public key (…); one key_id binds to one public key -- this looks like a key-rotation attempt, which is not supported and is indistinguishable from impersonation
  ```

  A `bundle import` or an `archive import` that carries such a key is refused the same way ([what `bundle` refuses](../reference/commands/share.md#what-bundle-refuses)). For the shared
  legacy id `author` the refusal says so and names the route ([a seed with no key-id file](first-run.md#a-seed-with-no-key-id-file)).
  `prikk trust author list` shows every key this repository has recorded, and [More Than One Machine](more-than-one-machine.md#3-check-an-author-out-of-band)
  compares one with the author's own. This is an impersonation guard, not a trust decision: it says nothing about whether the identity is trusted.
- **An author key can be retired in one repository of format 12, and in no other.** No other repository learns of it, and an archive does not carry it. Prikk has no
  revocation that reaches other repositories, and no rotation or expiry for author keys. `prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]` is
  for a lost or stolen machine. From then on `commit` and `rollback-draft` refuse to sign with the key here, and work under it that is not on one of your branches
  reads `retired`, not `sound`. Work on your branches stays `sound`. Your other machines, and the people you sent work to, keep calling the key's work `sound` until
  they run it too, and there is no undo.
- Format 12 is made by `prikk format upgrade --to 12`. A prikk that does not know format 12 then refuses the repository, and there is no way back. The walk through a lost
  machine is [More Than One Machine](more-than-one-machine.md#4-when-a-machine-is-lost). What a retirement says and does not:
  [Retiring an AUTHOR Key](../reference/trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12).
- A maintainer key can be removed, retired from a recorded point, or rotated ([`trust`](../reference/commands/trust.md#trust-maintainer-retire-and-rotate)).
  **`remove` is judged against all history:** everything the key signed stops verifying (`prikk verify` fails, naming it) until the key is added back with its original
  public key, and `seal`, `merge`, `branch create`, `tag create` and an adopting import refuse to build on it. `retire` and `rotate` (formats 9 to 12) keep what the key
  signed up to the point verifying and refuse what it signs after. `retire` and `remove` take `--plan-only`, which shows first what would stop verifying.
- Moving to another machine, and losing one, are in [More Than One Machine](more-than-one-machine.md): a key per machine, adopting the second machine's maintainer key,
  retiring or rotating a lost one, and what a lost author key can and cannot do.

## Which Key Signs What

- **An author key** signs the patches `commit` and `rollback-draft` make. The signature names the key, and is checked against no repository-wide author policy.
- **A maintainer key** signs what is published: `seal` signs the block, the ref state and the ref update, after checking the signer against this repository's adopted
  maintainer keys. The other operations that check the signer are listed at [Trust and Threats](../reference/trust-threat-model.md#trust-roots-and-roles).
- A signature binds the algorithm, the object type, the object id, the signer role and the key id. The two roles and what each needs are in [First Run](first-run.md#which-key-is-which).

## Current Key Inputs

Prikk reads each role's seed from a file, in exactly two places:

1. `PRIKK_AUTHOR_SEED_FILE` / `PRIKK_MAINTAINER_SEED_FILE`, if set: a path;
2. otherwise `author.seed` / `maintainer.seed` in the key directory ([where it is](first-run.md#where-your-keys-live)).

The key id written into signatures is resolved in this order:

1. `PRIKK_AUTHOR_KEY_ID` / `PRIKK_MAINTAINER_KEY_ID`, if set;
2. the key-id file beside the seed: `author.key-id` / `maintainer.key-id` in the key directory, or `<seed path>.key-id`. `prikk setup` and `prikk key generate --out`
   write it when they make a seed. The id is `ed25519-` and the first 16 hex characters of the public key;
3. otherwise the legacy role word, `author` / `maintainer`.

A key-id file must hold the id derived from its seed. A seed is never read from the environment: `PRIKK_AUTHOR_SEED` and `PRIKK_MAINTAINER_SEED` are ignored
([why](first-run.md#a-seed-in-the-environment-is-not-read)). A seed file holds a 32-byte Ed25519 secret seed as 64 hex characters. A missing file, a file that
group or others can read (Unix), a malformed seed, an empty or unsafe key id, and a key-id file that does not belong to its seed all refuse before signing.
[Troubleshooting](troubleshooting.md#setup-and-keys) has each message.

## Can I Sign Here?

`prikk key status` answers that question without signing anything and without printing a seed:

```text
prikk key status [path] [--role author|maintainer] [--format json]
```

For each role it reports which of the two seed inputs is in effect, the file it resolves to, whether that file is usable and if not why, the key id and where it came
from, and how that id relates to what this repository has recorded (`binding`). The options are at [`key`](../reference/commands/start.md#options-of-key) and the fields at
[JSON](../reference/json.md#key-status-v1). Two lines appear only when they apply: `retired: yes, in this repository` for an author key this repository retired, and a
`temporary file:` line for each file a `setup` or `key generate` that stopped left beside the key. No prikk command deletes key material, so those files are yours to look at and
remove.

It answers the question `commit` and `seal` answer when they refuse, from the same computation, so `usable: true` is a prediction of what the signing path will do.
The one exception is an author key this repository retired: `usable` stays `true`, and `retired` says that `commit` and `rollback-draft` will refuse.
**Not ready is an answer, not a failure:** every such state exits `0`. A non-zero exit means this repository's trust record cannot be read, a damaged trust chain for
example.

```sh
prikk key status --role author --format json
```

`--format json` prints a `key-status-v1` document, the form front-ends should read. It carries public material only.

### A repository that has no maintainer key

A repository made by `prikk init` has no maintainer key of its own, and that is a supported state: it is how a forge, a mirror or a build machine follows a branch. It does that
with `prikk bundle import --adopt` of a bundle the sender made with `--with-ref-log`, which publishes the sender's own signed records and **signs nothing here**
([Following One Branch From a Shared Place](shared-branch.md)).

What it cannot do is what a maintainer key signs: `seal`, `merge`, `ref complete`, `branch create`, `branch close`, `tag create`, and an adopting import of a bundle
**without** records. Each refuses and says what is missing. Where an import's reason names a command that signs, it says who runs it: whoever holds a maintainer key
([When an import does not move the branch](shared-branch.md#when-an-import-does-not-move-the-branch)). `commit` needs an author key, not a maintainer key, and works.
To see which side you are on, `prikk key status --role maintainer` reports whether a key is usable here, and `prikk trust maintainer list` which keys are adopted.

## Maintainer Trust Store Setup

```text
prikk trust maintainer add --key-id ID --public-key HEX
prikk trust maintainer remove --key-id ID   # everything the key signed stops verifying until it is added back
```

`ID` must be the key id the maintainer signer signs under, which `prikk key status --role maintainer` reports. `HEX` must be the lowercase 64-hex-character Ed25519 public
key that matches the maintainer seed file; `prikk key public --role maintainer` prints it. Adopting an id that is already adopted with the same key succeeds without change.

`add` refuses an id that is adopted with a different key, an id that was removed and is offered a different key, and a public key that the trust record has bound to another
id: [what `trust` does](../reference/commands/trust.md#trust-maintainer-add) and [what it refuses](../reference/commands/trust.md#what-trust-refuses). Adopting under another
local id would not help, because the id travels in every signature: another maintainer must sign under a distinct id. `add --format json` prints
[`trust-add-v1`](../reference/json.md#trust-add-v1), or a [`refusal-v1`](../reference/json.md#refusal-v1) document for a refusal.

This is trust on first use: the first public key seen for a key id is the one trusted for that id, also after `remove`. There is no remote trust distribution.

## Minimal Local Workflow

The shortest path is one command; [First Run](first-run.md) has the walkthrough and its output:

```sh
prikk setup ./sample-repo
```

It runs `init`, makes an author and a maintainer seed in your key directory, and adopts the maintainer key. To bring your own matched seed and public key instead, the same
result by hand:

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

`AUTHOR_SEED_FILE` and `MAINTAINER_SEED_FILE` are paths to mode-`0600` seed files you supply, and `MAINTAINER_PUBLIC_KEY_64_HEX` a value you supply. `prikk key generate --out <path>`
(on Windows `prikk key generate`, saved by hand) and `prikk key public --seed-file <path>` make them. Leave both `_FILE` variables unset to use the key directory, which is what
`prikk setup` writes.

The maintainer seed and public key must be the matched halves of one Ed25519 keypair. If they are not, `seal` refuses:

```text
error: invalid signature: maintainer signer public key does not match trusted key maintainer-key-id
```

## Seed Handling Warnings

Any seed or key value published in prikk's README, quick start, docs, tests, review packages or issue comments is a public example. It is compromised by publication and must
never be used for real signing.

Do not commit real seeds, paste them into issues, store them in shell history, print them in CI logs, or put them in release artifacts. Prikk provides no secret-storage boundary:
you own the generation, storage, backup, rotation and destruction of a seed outside prikk.

## Failure and Diagnostic Hints

- **A missing author seed** stops `commit`, and **a missing maintainer seed** stops `seal`. The refusal names the path it looked for and the command that creates the seed.
- **A seed file that group or others can read** is refused before signing, naming the mode and the `chmod` that fixes it.
- **A malformed seed, or an empty or unsafe key id,** is refused before signing.
- **An untrusted maintainer signer** stops `seal` from publishing. A repository with publication objects that do not verify against the local trust policy reports
  publication-trust issues through `verify` and `doctor` ([Troubleshooting](troubleshooting.md#trust)).
- **One case is information, not a failure:** history that only a `remotes/` ref reaches, and whose every maintainer signature is by a key you have not adopted. It is reported as
  *received history signed by \<key\>, which this repository has not adopted, is not verified*, and `verify` exits `0` when that is the only finding. Anything a local branch
  or tag reaches stays a failure ([what `verify` says of it](../reference/commands/repair.md#received-history-signed-by-a-key-this-repository-has-not-adopted)).

The wording of these messages is human diagnostic output, not a stable machine-readable contract.

## What Prikk Does Not Do With Keys

There is no credential helper, by design: `key generate --out` writes a seed once, where you name it (on Windows you save what `key generate` prints), and prikk manages nothing
after that. A keychain, passphrases, hardware signing, thresholds and remote trust are listed once, in [Current State](../reference/current-state.md#what-prikk-does-not-do).

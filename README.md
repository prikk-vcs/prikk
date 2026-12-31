<h1><a href="https://prikk.org/"><img src="https://raw.githubusercontent.com/prikk-vcs/prikk/main/assets/logo/prikk-header-520.png" alt="Prikk" width="360"></a></h1>

[![crates.io](https://img.shields.io/crates/v/prikk.svg)](https://crates.io/crates/prikk)
[![documentation](https://img.shields.io/badge/docs-prikk.org-brightgreen)](https://prikk.org/docs/)
[![license](https://img.shields.io/crates/l/prikk.svg)](LICENSE)
[![CI](https://github.com/prikk-vcs/prikk/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/prikk-vcs/prikk/actions/workflows/ci.yml)    
[Report a vulnerability](SECURITY.md)

**Prikk is a standalone distributed version control system built around block-oriented patch theory.**

Prikk keeps history in its own `.prikk/` format: work is recorded as signed patches and sealed into immutable blocks. Its paradigm and its concept are different from Git's; [From Git to prikk](https://prikk.org/docs/reference/git-mapping.html) shows how.

> **Prikk is an early implementation.** It suits
> architecture review, experimentation, and contribution. **Do not use Prikk as the sole store for important project history yet:** the
> repository format and command surface are still evolving, and future releases may require
> migration. See [Release and Compatibility](https://prikk.org/docs/reference/release-compatibility.html) for the
> pre-1.0 boundary.

## Project Goals

Prikk began with an idea about patches and a problem that comes with them.

- **The idea: manage each change on its own, by mathematical rules.** A patch holds one signed change.
  It keeps its identity and its signature wherever it goes, and it is never rewritten to fit the changes
  around it. Whether two changes can be combined should be a matter of calculation, not of guesswork.
- **The problem: patches pile up.** The more of them a history holds, the more there is to reason about.
  Prikk seals patches into blocks that never change, so that this reasoning can stay with the work at
  hand while the history behind it grows.

On that foundation, prikk aims to be:

- **exact:** it combines two lines of work only when either order gives the same result; otherwise it
  changes nothing and says why;
- **secure by default:** work is signed by its author and sealed by a maintainer, and each repository
  decides which maintainers' keys it trusts;
- **resilient:** after an interruption or damage, it says what happened and names the way out;
- **distributed:** a repository holds the whole history of its branches, needs no server, and exchanges
  signed history with others;
- **easy to use every day,** alone or with others;
- **fast,** also when the history is long.

[Current State](https://prikk.org/docs/reference/current-state.html) says how far these aims are reached, and
[Patch Theory](https://prikk.org/docs/reference/patch-theory.html) how far the mathematics is.

## Install

```sh
curl -fsSL https://github.com/prikk-vcs/prikk/releases/latest/download/install.sh | sh
```

This downloads the prebuilt archive for your platform (Linux, or macOS on Apple Silicon), verifies
its checksum, and installs `prikk` to `~/.local/bin`. On Windows, in PowerShell:

```powershell
irm https://github.com/prikk-vcs/prikk/releases/latest/download/install.ps1 | iex
```

It verifies the checksum too, and installs to `%LOCALAPPDATA%\Programs\prikk`. Also available as
`cargo binstall prikk`, `cargo install prikk --locked`, or a direct download from the [release
page](https://github.com/prikk-vcs/prikk/releases). The [install guide](https://prikk.org/docs/guide/install.html)
covers pinning a version, checking a download by hand, building from source and uninstalling;
[Platforms](https://prikk.org/docs/reference/platform-support.html) says what runs where.

Every release tag is signed by the project's one maintainer key. The checksum beside each download
shows that the download is what the release page published, not who published it. There is no
support window before 1.0 ([how prikk releases](https://prikk.org/docs/reference/release-compatibility.html#how-prikk-releases)).

## Quick Start

```sh
prikk setup ./sample-repo
cd ./sample-repo
echo "hello prikk" > readme.txt
prikk commit -m "genesis"
prikk seal --allow-no-audit
```

`setup` makes the repository, generates **your own** author and maintainer keys in your key directory,
and adopts the maintainer key. Nothing is exported: every later `prikk` run finds the keys there.
`seal` needs `--allow-no-audit` because prikk runs no audits ([Current State](https://prikk.org/docs/reference/current-state.html)).
`prikk log` then shows what you sealed and `prikk verify` checks it.

**The seeds `setup` writes are real signing keys and are yours alone.** It prints where they are, not
the seeds. [Security and Signing](https://prikk.org/docs/guide/security-setup.html) says what to do with them.

Every command accepts `--help` for its own usage:

```text
prikk <command> --help   # or: prikk help <command>
```

## Where to go

- [Tutorial](https://prikk.org/docs/guide/tutorial.html): the same first repository, one command at a time, key setup
  included. When a command refuses, [Troubleshooting](https://prikk.org/docs/guide/troubleshooting.html) is organized
  by the message you saw, and the [FAQ](https://prikk.org/docs/guide/faq.html) answers why a step works the way it does.
- [Commands](https://prikk.org/docs/reference/commands.html): every command, with its exit codes and refusals.
  Building a tool on prikk: [JSON](https://prikk.org/docs/reference/json.html) says what a consumer may rely on.
- [Current State](https://prikk.org/docs/reference/current-state.html): what works, and the limits worth knowing
  before relying on it.
- [Trust and Threats](https://prikk.org/docs/reference/trust-threat-model.html): what a signature proves and what it
  does not. [SECURITY.md](SECURITY.md) says how to report a problem.
- [Contributing](./CONTRIBUTING.md): how work is reviewed here and the gates every change passes.
- [What is being worked on](./ROADMAP.md), and the [design records](./rfcs/README.md) behind it.
- The whole [documentation](https://prikk.org/docs/), and its sources in [docs/src](./docs/src).

## Crates

`prikk` is the command-line tool and the one supported surface. The other crates are what it is built from, published so that it can be installed from crates.io, and are not a product of their own.

The library crates have no stability promise in v0 ([Architecture](https://prikk.org/docs/reference/architecture.html#crate-graph) lists them, and [Non-Goals](https://prikk.org/docs/reference/non-goals.html) says why). Build on the command line's `--format json` output.

| Crate | Purpose | Docs | Dependencies |
|---|---|---|---|
| [`prikk`](https://crates.io/crates/prikk) | The command-line tool: a standalone distributed version control system | [prikk.org/docs](https://prikk.org/docs/) | [![Dependency Status](https://deps.rs/crate/prikk/latest/status.svg)](https://deps.rs/crate/prikk/latest) |
| [`prikk-store`](https://crates.io/crates/prikk-store) | Repository storage engine: layout, object storage, WAL durability, verification and patch replay | [API docs](https://docs.rs/prikk-store) | [![Dependency Status](https://deps.rs/crate/prikk-store/latest/status.svg)](https://deps.rs/crate/prikk-store/latest) |
| [`prikk-object`](https://crates.io/crates/prikk-object) | Object identity, canonical encoding and payload types | [API docs](https://docs.rs/prikk-object) | [![Dependency Status](https://deps.rs/crate/prikk-object/latest/status.svg)](https://deps.rs/crate/prikk-object/latest) |
| [`prikk-replay`](https://crates.io/crates/prikk-replay) | Replay and lifecycle semantics for repositories | [API docs](https://docs.rs/prikk-replay) | [![Dependency Status](https://deps.rs/crate/prikk-replay/latest/status.svg)](https://deps.rs/crate/prikk-replay/latest) |
| [`prikk-crypto`](https://crates.io/crates/prikk-crypto) | Ed25519 signing and verification | [API docs](https://docs.rs/prikk-crypto) | [![Dependency Status](https://deps.rs/crate/prikk-crypto/latest/status.svg)](https://deps.rs/crate/prikk-crypto/latest) |
| [`prikk-hash`](https://crates.io/crates/prikk-hash) | SHA-256 hash primitives | [API docs](https://docs.rs/prikk-hash) | [![Dependency Status](https://deps.rs/crate/prikk-hash/latest/status.svg)](https://deps.rs/crate/prikk-hash/latest) |
| [`prikk-error`](https://crates.io/crates/prikk-error) | Shared error taxonomy | [API docs](https://docs.rs/prikk-error) | [![Dependency Status](https://deps.rs/crate/prikk-error/latest/status.svg)](https://deps.rs/crate/prikk-error/latest) |
| [`prikk-ffi`](https://crates.io/crates/prikk-ffi) | Windows and macOS system-call bindings: file identity, process liveness, machine identity | [API docs](https://docs.rs/prikk-ffi) | [![Dependency Status](https://deps.rs/crate/prikk-ffi/latest/status.svg)](https://deps.rs/crate/prikk-ffi/latest) |

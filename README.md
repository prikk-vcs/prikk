<h1><a href="https://prikk.org/"><img src="https://raw.githubusercontent.com/prikk-vcs/prikk/main/assets/logo/prikk-header-520.png" alt="Prikk" width="360"></a></h1>

[![crates.io](https://img.shields.io/crates/v/prikk.svg)](https://crates.io/crates/prikk)
[![documentation](https://img.shields.io/badge/docs-prikk.org-brightgreen)](https://prikk.org/docs/)
[![license](https://img.shields.io/crates/l/prikk.svg)](LICENSE)
[![CI](https://github.com/prikk-vcs/prikk/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/prikk-vcs/prikk/actions/workflows/ci.yml)    
[Report a vulnerability](SECURITY.md)

**Prikk is a standalone distributed version control system built around block-oriented patch theory.**

Prikk keeps history in its own `.prikk/` repository format. It is not a Git wrapper and does not use
`.git/` as a storage backend. Work is recorded as signed patches and sealed into immutable blocks.

> **Prikk is an early implementation, and not a production replacement for Git.** It suits
> architecture review, experimentation, and contribution. **Do not use Prikk as the sole store for important project history yet:** the
> repository format and command surface are still evolving, and future releases may require
> migration. See [Release and Compatibility](./docs/src/reference/release-compatibility.md) for the
> pre-1.0 boundary.

## Project Goals

These are aims. [Current State](./docs/src/reference/current-state.md) says what is reached today.

- easy to use every day, alone or with others;
- safe and secure by default: signatures are bound to a role, and prikk refuses when a check cannot be made;
- resilient: after an interrupted command or damage, prikk says what happened and names the way out;
- distributed: a repository holds the whole history of each branch it holds, and exchanges signed history with others;
- fast for long histories;
- able to explain why it cannot prove a combination of changes safe.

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
page](https://github.com/prikk-vcs/prikk/releases). The [install guide](./docs/src/guide/install.md)
covers pinning a version, checking a download by hand, building from source and uninstalling;
[Platforms](./docs/src/reference/platform-support.md) says what runs where.

Every release tag is signed by the project's one maintainer key. The checksum beside each download
shows that the download is what the release page published, not who published it. There is no
support window before 1.0 ([how prikk releases](./docs/src/reference/release-compatibility.md#how-prikk-releases)).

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
`seal` needs `--allow-no-audit` because prikk runs no audits ([Current State](./docs/src/reference/current-state.md)).
`prikk log` then shows what you sealed and `prikk verify` checks it.

**The seeds `setup` writes are real signing keys and are yours alone.** It prints where they are, not
the seeds. [Security and Signing](./docs/src/guide/security-setup.md) says what to do with them.

Every command accepts `--help` for its own usage:

```text
prikk <command> --help   # or: prikk help <command>
```

## Where to go

- [Tutorial](./docs/src/guide/tutorial.md): the same first repository, one command at a time, key setup
  included. When a command refuses, [Troubleshooting](./docs/src/guide/troubleshooting.md) is organized
  by the message you saw, and the [FAQ](./docs/src/guide/faq.md) answers why a step works the way it does.
- [Commands](./docs/src/reference/commands.md): every command, with its exit codes and refusals.
  Building a tool on prikk: [JSON](./docs/src/reference/json.md) says what a consumer may rely on.
- [Current State](./docs/src/reference/current-state.md): what works, and the limits worth knowing
  before relying on it.
- [Trust and Threats](./docs/src/reference/trust-threat-model.md): what a signature proves and what it
  does not. [SECURITY.md](SECURITY.md) says how to report a problem.
- [Contributing](./CONTRIBUTING.md): how work is reviewed here and the gates every change passes.
- [What is being worked on](./ROADMAP.md), and the [design records](./rfcs/README.md) behind it.
- The whole [documentation](https://prikk.org/docs/), and its sources in [docs/src](./docs/src).

## Crates

`prikk` is the command-line tool and the one supported surface. The other crates are what it is built from, published so that it can be installed from crates.io, and are not a product of their own.

The library crates have no stability promise in v0 ([Architecture](./docs/src/reference/architecture.md#crate-graph) lists them, and [Non-Goals](./docs/src/reference/non-goals.md#the-library-crates-are-not-a-supported-dependency-surface) says why). Build on the command line's `--format json` output.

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

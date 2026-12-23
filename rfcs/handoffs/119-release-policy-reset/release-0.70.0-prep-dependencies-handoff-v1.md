# Release 0.70.0 preparation: `rustix`, and `--locked` (handoff)

**LIVE, 2026-12-23.** Owner, 2026-12-23: *"Yes. Accepted."* **Part of the release preparation: do it before P3,** as soon as the part you are in allows. Two commits. It goes in the same series report, as its own section.

## 1. `rustix` 1.1.4 to 1.1.7

RUSTSEC-2026-0486 (*unsound*, patched in 1.1.6): the extended-attribute functions of `rustix::fs`. **prikk calls none of them,** so no user was exposed; `rustix` is in the shipped Linux and macOS binaries, and the audit has shown the warning since 0.66.0.

- `cargo update -p rustix`. Run by me on `f0ec1482`: `rustix` 1.1.4 → 1.1.7 and `libc` 0.2.186 → 0.2.192, nothing else. Report the whole `Cargo.lock` diff; if another package moves, stop and report.
- `THIRD-PARTY-NOTICES` in the same commit (`notices-generate`).
- `cargo audit --no-fetch`: exit 0, and only the `pin-project-lite` warning (*yanked*, tools only) is left.
- Read what changed in `rustix` 1.1.5 to 1.1.7 for the functions we call (files, locks, process), and say what you found.
- **The binary changes, so P2 runs after this commit:** the memory pair and the smoke. If either has already run, run it again.
- **CHANGELOG:** one line under *Changed*, saying that prikk calls none of the affected functions. Not under *Security*: nothing prikk does was affected.

## 2. `cargo install prikk --locked`

Without `--locked`, Cargo ignores the `Cargo.lock` we ship and takes the newest compatible versions, a set we never tested.

- Add it wherever a user is told to run `cargo install prikk`: `README.md`, `docs/src/guide/install.md`, `release-compatibility.md`, and both installer templates with their tests (`git grep -n "cargo install" | grep prikk`). The install guide says why, in one sentence.
- **Run it once against the published crate, into a temporary root, with your own `HOME`:** `cargo install prikk --version 0.69.0 --locked --root <tmp>`, then `prikk --version`.
- `cargo binstall` downloads our built binary; leave it.
- **CHANGELOG:** one line under *Changed*, for what the installers print.

## Not in this round

`windows-sys`, its exact pin, and every other dependency: the first work of 0.71.0 (ROADMAP).

# Development

The implementation follows the design-first sequence:

1. A written proposal, an RFC under `rfcs/proposed/`: what is true today, the design, the controls.
2. Design review, until the RFC is accepted and before code is written.
3. Implementation and testing against the gates, one self-contained increment per review round.

Release preparation follows the separate
[release, versioning, and compatibility](../reference/release-compatibility.md) policy. A listed gate is
not passing evidence unless it was observed for the exact commit or release under review.

Run the standard checks before you submit a change, all 15 of them, with one script:

```sh
scripts/gates.py
```

It prints one `<name> <exit>` line per gate as it finishes (and again as a summary), and exits 0
only when every one of the 15 does. `scripts/gates.py --list` prints every gate's name and its
command line, one gate to a line, and exits 0 without running any of them; any other argument is refused at exit 2, naming the argument,
rather than running the full suite.

Each gate runs under an R1 (`systemd-run --user`)
scope when that is on `PATH`; otherwise the script says plainly that it ran without one, rather
than silently skipping it. It is a `.py` file, not a `.sh` one, on purpose: this project's own
governed-procedure
scanner (`tools/release-policy/src/command_scan/`) has no model of shell control flow, and
`scripts/gates.py`'s orchestration (looping over the gates, wrapping each conditionally, aggregating
exit codes) cannot be expressed as a `.sh` file without being read as a wall of unclassified
commands under that scanner's own, deliberately simple grammar.

The 15 gates, verbatim:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo +1.85.0 test --workspace --locked
cargo +1.85.0 check --workspace --all-targets --locked
git diff --check
cargo audit --no-fetch
RUSTDOCFLAGS="-D rustdoc::private_intra_doc_links" cargo doc --workspace --no-deps
cargo run --locked -p prikk-release-policy -- check
cargo run --locked -p prikk-release-policy -- boundary-check
cargo run --locked -p prikk-release-policy -- reference-check
cargo run --locked -p prikk-release-policy -- size-check
cargo run --locked -p prikk-release-policy -- notices-check
cargo clippy --workspace --all-targets --all-features --locked --target x86_64-pc-windows-gnu -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked --target x86_64-apple-darwin -- -D warnings
```

### `notices-check`

`THIRD-PARTY-NOTICES`, at the repository root, is **generated** (`cargo run -p prikk-release-policy -- notices-generate`) from the
resolved graph: every crate linked into the `prikk` binary on any of the four release targets (normal dependencies only; no
proc-macro, build or development crates; not the workspace's own crates), with its SPDX expression, the targets that link it, and
the full text of each licence file its published package ships. `notices-check` regenerates it and fails when the committed file
differs, so changing a dependency means regenerating and committing the notices in the same change. It also fails, naming the
crate, when a linked crate's package ships no licence file: there is no fallback text. The same file is copied into every release
archive and installed by both AUR packages.

### The cross-target rows

The last two gates above (Windows and macOS `clippy`) run every time now, not only when a change
touches `#[cfg(target_os)]`-gated code: running them always costs little next to the other thirteen,
and making them conditional already let a Windows failure through twice.

They exist because "touching cfg-gated code" is broader than adding a `#[cfg(target_os)]` line
yourself: it also covers adding un-gated code to a file that already contains that gating. That shape
adds no `cfg` line to your diff, so it is easy to miss — and missing it once left the project's own
main branch red on the macOS and Windows Clippy jobs for three consecutive changes, which is the
reason these two no longer depend on anyone noticing.

## Building the documentation

The book uses Mermaid diagrams, which are rendered by the `mdbook-mermaid` preprocessor. Both tools are
needed to build it:

```sh
cargo install mdbook --no-default-features --features search --vers "^0.5" --locked
cargo install mdbook-mermaid --vers "^0.17" --locked
mdbook build docs
```

`mdbook build` fails with a clear message if the preprocessor is missing, so a stale toolchain cannot
silently produce diagrams as code blocks. The Mermaid assets are vendored under `docs/`, so the built
book renders offline and fetches nothing.

**Two checks run on the built book**, in CI on every pull request and every push to `main` that touches `docs/`, `README.md`, `scripts/check-book.py` or `crates/prikk-cli/` (`.github/workflows/docs-pr.yml`), and you can run them the same way:

```sh
python3 scripts/check-book.py --build docs
```

A placeholder such as `<id>` outside a code span is an HTML tag to mdBook: the reader sees nothing where it stood, and the build says `unclosed HTML tag`. Put it in a code span or write `\<id\>`. `check-book.py` reads the built HTML and fails on a link to `#fragment` whose id the built page does not hold; it derives no id itself, so it cannot disagree with mdBook about how a heading becomes one.

The workspace declares Rust 1.85 as its minimum supported version. Verify that contract with the exact
minimum toolchain and locked dependency graph:

```sh
cargo +1.85.0 check --workspace --all-targets --locked
cargo +1.85.0 test --workspace --locked
cargo +1.85.0 build --workspace --locked
```

Strict Clippy remains a current-stable quality gate. It is not an MSRV gate because Clippy's lint set
changes with the toolchain.

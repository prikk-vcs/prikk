# Install

Prikk installs in any of these ways: [the shell installer](#the-shell-installer) (Linux and macOS),
[the Windows installer](#the-windows-installer), [the Arch Linux packages](#arch-linux-aur), `cargo binstall prikk`, a
direct download from the [release page](https://github.com/prikk-vcs/prikk/releases), or
`cargo install prikk --locked` from crates.io ([build from source](#build-from-source)). The rest of this page
covers the steps a new user usually gets stuck on: checking what you downloaded, putting the binary on
`PATH`, and confirming that it runs.

## The shell installer

```sh
curl -fsSL https://github.com/prikk-vcs/prikk/releases/latest/download/install.sh | sh
```

**What it does, exactly**: detects your OS and CPU architecture (`uname -s`/`uname -m`); downloads
that platform's release archive and its `.sha256` file from the same release page URLs the manual
path uses; verifies the checksum with `sha256sum -c` (or `shasum -a 256 -c` on macOS, which has no
`sha256sum` by default) and **installs nothing if verification fails**; extracts the `prikk` binary
to `~/.local/bin` (`chmod +x`) and the two licence files into a `share/licenses/prikk` directory (where: see [Licences](#licences)); and, if that directory is not already on `PATH`, appends one clearly
marked block to your shell's startup file (`~/.bashrc` for bash, `~/.zshrc` for zsh) so a later uninstall can find and remove exactly that
block, and nothing else. **It never creates a startup file:** when the file is missing, or your shell is another one, the installer
prints the `export PATH=...` line for you to add, and writes nothing.

**Generated, not hand-maintained.** `install.sh`/`uninstall.sh` are produced by
`prikk-release-policy generate-installer` and attached as release assets at publish time, the same
way the tarballs and their checksums are — never committed to the repository as tracked files.
Their source template lives in `tools/release-policy/templates/`, reviewed like any other change to
this project.

**What it claims, and what it does not.** A passing checksum proves the file you received matches
what the release page published; it does not prove *who* published it.
In v0 one maintainer key signs every release tag — see
[how prikk releases](../reference/release-compatibility.md#how-prikk-releases). The script prints this
same statement when it finishes, rather than only stating it here.

**Supported today**: Linux (`x86_64`, `aarch64`) and macOS (Apple Silicon only — there is no
prebuilt binary for Intel Macs). **On Windows, this script refuses** — it is a POSIX shell script,
unusable there — and points at [the Windows installer](#the-windows-installer) below, rather than
silently doing nothing or guessing.

**Version selection**: defaults to the latest release. Pin one with `sh install.sh --version X.Y.Z`
or `PRIKK_INSTALL_VERSION=X.Y.Z` — the form a CI pipeline typically wants, so a workflow does not
silently pick up a new release mid-pipeline. Override the install directory with `--prefix DIR` or
`PRIKK_INSTALL_DIR`.

**Read it before you run it, if you prefer**: `curl -fsSL <url> -o install.sh`, open it in an
editor, then `sh install.sh`. It is a single self-contained file — nothing it does is hidden behind
a second download.

**Re-running is safe.** It overwrites the binary with the same (or a newly pinned) version and does
not duplicate the marked `PATH` block if one already exists.

**Uninstalling**:

```sh
curl -fsSL https://github.com/prikk-vcs/prikk/releases/latest/download/uninstall.sh | sh
```

Removes the binary from its install directory, the two licence files (see [Licences](#licences)), and the marked `PATH` block (with the one blank line the installer wrote above it) from
whichever shell startup file has it, and nothing else — an unrelated file in the same directory, or unrelated lines
in the same startup file, are left untouched. The startup file is rewritten in place, so its mode and any symlink to it (a dotfiles
manager's layout) are kept; one corner: a file that did not end in a newline ends in one afterwards. Because an in-place rewrite can be cut short, the uninstaller keeps a copy beside the file (`<file>.prikk-uninstall-backup`) until the rewrite has finished and removes it then; if the uninstall stops in between, the copy stays, the message names it and the `cp -p` command that puts it back, and a later uninstall refuses to run over it until you remove it. If you installed with a custom directory, name the same
one to the uninstaller: `curl -fsSL <url> | sh -s -- --prefix /custom/path`, or
`PRIKK_INSTALL_DIR=/custom/path` in the environment. Giving both is accepted only when they agree. The
uninstaller refuses, and removes nothing, when `--prefix` has no value or an empty one, when `--prefix`
and `PRIKK_INSTALL_DIR` name different directories, and when it is given any argument it does not
recognize.
Neither script touches any repository's own `.prikk` directory — delete those yourself if you no
longer want that history tracked.

**One real caveat about the `PATH` edit**: macOS Terminal starts a login shell, which reads
`~/.bash_profile`, not `~/.bashrc`, unless your own `~/.bash_profile` already sources it. The
installer still writes to `~/.bashrc` (or `~/.zshrc` for zsh), when that file exists — the file an interactive non-login
shell reads on Linux, and the common case this script optimizes for — and says so when it runs; if
your `~/.bash_profile` does not source `~/.bashrc`, add the `PATH` line manually, or add
`. ~/.bashrc` to `~/.bash_profile` yourself.

## The Windows installer

```powershell
irm https://github.com/prikk-vcs/prikk/releases/latest/download/install.ps1 | iex
```

**What it does, exactly**: decides the architecture from Windows' own processor environment
variables (`$env:PROCESSOR_ARCHITEW6432` when set, else `$env:PROCESSOR_ARCHITECTURE` — never a
.NET API); downloads that platform's release `.zip` and its `.sha256` from the same release
page URLs the manual path uses; verifies the checksum with `Get-FileHash` and **installs nothing if
verification fails**; extracts `prikk.exe`, `LICENSE` and `THIRD-PARTY-NOTICES` to
`%LOCALAPPDATA%\Programs\prikk`; and, if that
directory is not already on your user `PATH`, adds it — see **The `PATH` change**, below.

**Generated, not hand-maintained.** Exactly like `install.sh`/`uninstall.sh` above,
`install.ps1`/`uninstall.ps1` are produced by `prikk-release-policy generate-installer` and attached
as release assets at publish time — never committed to the repository as tracked files. Their
source template lives beside `install.sh`'s own, in `tools/release-policy/templates/`.

**What it claims, and what it does not.** The same statement as the shell installer's: a passing
checksum proves the file you received matches what the release page published; it does not prove
*who* published it. The script prints this itself when it finishes, the same as `install.sh` does.

**`prikk.exe` is not code-signed, and Windows may warn or block it.**

**Supported today**: `x64` Windows installs the x64 build. **ARM64 Windows** installs the x64 build
too, which runs under Windows' own x64 emulation. Any other architecture refuses with a pointer to
the manual `.zip` download or `cargo install prikk --locked`, the same way the shell installer refuses an
Intel Mac.

**Version and install-directory overrides**: environment variables only —
`PRIKK_INSTALL_VERSION=X.Y.Z` and `PRIKK_INSTALL_DIR=<path>`, set before the one-liner above. There
are no `--version`/`--prefix` flags here, unlike `install.sh`: the one-line `irm | iex` form
evaluates the downloaded script as if it were typed at the prompt, with no way to forward
positional arguments to it the way `sh -s -- --version X.Y.Z` can.

**The `PATH` change.** The installer adds its install directory to your **user** `PATH` (never the
machine `PATH`), without asking first — the same no-prompt rule `install.sh` follows for its own
`PATH` edit. It records in a marker file, inside the install directory, that it made the change;
`uninstall.ps1` removes the `PATH` entry only if that marker says *this* installer added it, so a
directory you had already put on `PATH` yourself beforehand is left alone.

**Execution policy.** The one-line form above is unaffected by execution policy: code piped into
`Invoke-Expression` runs as if typed at the prompt, which is not the code path execution policy
gates. If you instead save the file first (`irm <url> -o install.ps1`, the same "read it before you
run it" option the shell installer offers) and try to run that file directly, PowerShell's default
policy will likely block it — either `Unblock-File .\install.ps1` first, or run it as
`powershell -ExecutionPolicy Bypass -File install.ps1`.

**Re-running is safe.** It overwrites `prikk.exe` with the same (or a newly pinned) version and
does not add a duplicate `PATH` entry if one is already there.

**Uninstalling**:

```powershell
irm https://github.com/prikk-vcs/prikk/releases/latest/download/uninstall.ps1 | iex
```

Removes `prikk.exe`, `LICENSE` and `THIRD-PARTY-NOTICES`, the marker file, the install directory itself if it is then empty,
and the `PATH` entry — the last only if the marker says this installer's own run added it. If you installed with
a custom `PRIKK_INSTALL_DIR`, set the same value before running the uninstaller too. `uninstall.ps1`
takes no arguments (the environment variable is its only override, as for `install.ps1`) and refuses
any it is given.

## Arch Linux (AUR)

Two packages, [`prikk`](https://aur.archlinux.org/packages/prikk) and
[`prikk-bin`](https://aur.archlinux.org/packages/prikk-bin), are **generated and pushed to the AUR by
the release workflow** (the `aur-build` and `aur-push` jobs) for every tagged release — not
hand-maintained. This differs from `install.sh`/`install.ps1` above: those are attached as release
assets, while these are pushed straight into each package's own AUR git repository.

**`prikk-bin`** installs the prebuilt binary and needs no key. Its PKGBUILD carries no
`validpgpkeys` — the checksum is all it verifies. As elsewhere on this page: a passing checksum
proves the package you received matches what the release published; it does not prove *who*
published it. Before building, `paru -G prikk-bin` downloads its PKGBUILD for reading: check that
its `source_x86_64`/`source_aarch64` URLs point at
`github.com/prikk-vcs/prikk/releases/download/`.

```sh
paru -S prikk-bin   # or: yay -S prikk-bin
```

**`prikk`** builds from the signed source tag instead, and needs one step first that `prikk-bin`
does not: import the release key, using the same command [Verify the
tag](#verify-the-tag) below already uses.

```sh
curl -fsSL https://github.com/nabbisen.gpg | gpg --import
```

**This step is not optional.** AUR helpers cannot fetch the key for you: it is on no public
keyserver — neither `keys.openpgp.org` nor `keyserver.ubuntu.com` has it. Without the import,
`makepkg` stops with "unknown public key". Once the key is imported, read the PKGBUILD before building:

```sh
paru -G prikk   # downloads the PKGBUILD (and .SRCINFO) for reading; builds nothing
```

and check that `validpgpkeys` names `25757DA6CBF7022C4E14CCAC1B3066B87DB99A34` and that the
`source=` line ends in `?signed`. Anyone with AUR push access to the `prikk` package controls its
text, and could delete `validpgpkeys` and the `?signed` suffix on `source=` entirely, leaving no
signature check at all. The signature protects the *source* only for as long as the PKGBUILD is the
one the release workflow itself generated and pushed — so check those two fields yourself before
every build.

```sh
paru -S prikk   # or: yay -S prikk
```

`makepkg` verifies the tagged source against the imported key before building; a tag whose signature
does not verify never reaches `cargo build`. That check accepts a signature only from a fingerprint
actually listed in the PKGBUILD's own `validpgpkeys` — importing the wrong key cannot pass it.

## Licences

Prikk is licensed under the Apache License 2.0. **Every release archive carries two licence files beside the binary:**
`LICENSE` (prikk's own) and `THIRD-PARTY-NOTICES`, which names each crate linked into the binary on any release target (its
version, its SPDX licence expression, the targets that link it) and reproduces the full text of each licence file that crate
ships. The notices are generated from the dependency graph and checked on every change (`notices-check`, one of the project's
gates), so a dependency cannot land without them. `prikk` and `prikk-bin` from the AUR install both files under
`/usr/share/licenses/prikk/`. **The installer scripts install both files too:**
- `install.sh` puts them in `<parent>/share/licenses/prikk` when the install directory is named `bin` **and `<parent>/share` already
  exists** (the default `~/.local/bin` on an ordinary system gives `~/.local/share/licenses/prikk`, as `/usr/bin` has
  `/usr/share/licenses/prikk`), and otherwise in `<install directory>/share/licenses/prikk`. The rule is chosen so that an uninstall
  can undo the install exactly: it never creates a directory outside the one you named unless `share` was already there, so
  `--prefix ~/bin` makes no `~/share`. `--prefix` and `PRIKK_INSTALL_DIR` move them with the binary.
- `install.ps1` puts them in the install folder beside `prikk.exe`.
- An archive from an older release may carry neither file; see [what older releases
  left](../reference/release-compatibility.md#what-older-releases-left).

## Verify the checksum

Every downloaded release archive ships beside a `.sha256` file recording its SHA-256 digest —
for example, `prikk-x86_64-unknown-linux-gnu.tar.gz` ships beside
`prikk-x86_64-unknown-linux-gnu.tar.gz.sha256`. Download both into the same directory, then verify
from inside it, substituting the archive name for your platform.

**Linux**:

```sh
sha256sum -c prikk-x86_64-unknown-linux-gnu.tar.gz.sha256
```

**macOS** (no `sha256sum` by default; `shasum` reads the identical file format):

```sh
shasum -a 256 -c prikk-aarch64-apple-darwin.tar.gz.sha256
```

Both print `<archive name>: OK` on success and exit non-zero on a mismatch.

**Windows** (PowerShell):

```powershell
$expected = (Get-Content prikk-x86_64-pc-windows-msvc.zip.sha256).Split(' ')[0]
$actual = (Get-FileHash prikk-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLower()
$expected -eq $actual
```

This should print `True`. **Unverified on a Windows machine** — this command was derived from how
the release build produces the checksum file (a lowercase hex digest, matching `sha256sum`'s own
format), not confirmed by running it.

A passing checksum means the download was not damaged in transit. It does not show that the file is genuine:
whoever can replace an asset can replace its checksum too. To check that a release came from the project's key, see
[Verify the tag](#verify-the-tag) below. The wider caveats are in [Release, Versioning, and
Compatibility](../reference/release-compatibility.md#core-caveats).

## Verify the tag

Release tags are signed with the project's one maintainer key. Its fingerprint is:

    25757DA6CBF7022C4E14CCAC1B3066B87DB99A34

Fetch the key, then check the tag of the version you installed. The check runs in a clone of the repository, so
you need one (an installed binary has none):

```sh
curl -fsSL https://github.com/nabbisen.gpg | gpg --import
git clone https://github.com/prikk-vcs/prikk && cd prikk
git verify-tag --raw X.Y.Z 2>&1 | grep VALIDSIG   # X.Y.Z: the version `prikk --version` prints
```

`git verify-tag --raw` prints the `VALIDSIG` line on stderr, hence `2>&1`. Its **last field** must equal the fingerprint
above; that is the check. The warning *"This key is not certified with a trusted
signature"* is expected unless you have certified the key yourself (`gpg --lsign-key`). What matters is the fingerprint
match.

What the tag covers: **the source at the tagged commit.** The release binaries are built from that tag by the release
workflow and are **not signed**, so the tag does not cover them. A checksum (above) detects a damaged download, not a
substituted one.

## Build from source

Prebuilt archives cover four targets: `x86_64` and `aarch64` Linux, `aarch64` macOS, and `x86_64`
Windows. Anywhere else, build it yourself — there is no separate porting step:

```sh
cargo install prikk --locked   # from crates.io, and puts it on PATH for you
```

**Keep `--locked`.** Without it, Cargo ignores the `Cargo.lock` that ships with the crate and takes the newest compatible version of every dependency, a set that was never tested together with this release.

or from a clone, which is also what you want when working on Prikk itself:

```sh
git clone https://github.com/prikk-vcs/prikk
cd prikk
cargo build -p prikk --release --locked   # binary at target/release/prikk
```

### Other Linux architectures

**Fully supported.** Nothing in Prikk is gated on CPU architecture — only on the operating system —
so any architecture Rust targets on Linux builds and runs with no reduction in capability.

### FreeBSD, OpenBSD, and other platforms

**They build, but they are read-only.** Prikk compiles for FreeBSD, and nothing in it is
OpenBSD-specific, so the same applies there — but **repository mutation is refused at runtime on any
platform other than Linux, macOS, and Windows**:

```
error: i/o error: repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities
```

So `init`, `commit`, and `seal` will not work. Reading an existing repository does — `verify`, `log`,
`status`, `doctor`, and the other read-only commands.

**This is a review boundary rather than a technical one.** FreeBSD has the filesystem primitives
Prikk's POSIX path uses; what it does not have is a durability implementation anyone has reviewed, or
CI that exercises one. Prikk refuses rather than writing history through a path nobody has audited.
Support for them is [not
scheduled](https://github.com/prikk-vcs/prikk/blob/main/ROADMAP.md#future-themes). [Platform Support](../reference/platform-support.md) states what each supported platform
guarantees, including two narrower guarantees on Windows.

## Put the binary on `PATH`

`cargo binstall`/`cargo install` place the binary in Cargo's own bin directory (`~/.cargo/bin` on
Linux/macOS), which is normally already on `PATH` once Rust is installed.

For a direct download, move the extracted `prikk` (or `prikk.exe` on Windows) into a directory
already on your `PATH` — `~/.local/bin` is a common choice on Linux/macOS if it's already there —
or add the directory you placed it in to `PATH` yourself.

## Confirm it worked

```sh
prikk --version
```

prints the version you installed, in the form:

```
prikk <version>
```

Check that `<version>` matches the release you downloaded — that match is the actual
verification, not any particular number this page could show.

If the shell reports "command not found" instead, the binary is not on `PATH` yet.

## Next: Tutorial

Installing the binary configures no signing keys. Continue with the [Tutorial](tutorial.md) — it
walks through your first commit and seal, key setup included. [First Run](first-run.md) is the page about the keys alone, and can be read first.
[Security and Signing Setup](security-setup.md) covers real key handling once you are past that.

## Uninstalling

Prikk places nothing outside its own binary, its two licence files (see [Licences](#licences)) and, inside each repository it
manages, a `.prikk` directory. `uninstall.sh` and `uninstall.ps1` (pass the same `--prefix` or `PRIKK_INSTALL_DIR` you installed with)
remove exactly the binary, those two files, and what the installer added to `PATH` (a block in a startup file that already existed:
the installer never creates one). **After an install and an uninstall the file system
is as it was**, with one exception stated here: the install directory itself, which the installer makes if it is missing, is left
(`install.ps1`'s folder is removed when empty). The directories the installer made for the licence files go too, each only when
empty and only after the one below it went: `prikk`, then `licenses`, and, when they were put inside the install directory, `share`.
The `share` that existed before is never removed. One corner the script cannot see: a `licenses` directory that was already there and
empty is removed with `prikk`. By hand: delete the binary and the licence files, and remove `.prikk` from any repository whose history
you no longer want tracked.

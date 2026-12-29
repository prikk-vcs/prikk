# Install

Prikk installs with [the shell installer](#the-shell-installer) (Linux and macOS), [the Windows installer](#the-windows-installer), [the Arch Linux packages](#arch-linux-aur), `cargo binstall prikk`, a download from the [release page](https://github.com/prikk-vcs/prikk/releases), or `cargo install prikk --locked` ([build from source](#build-from-source)). The rest of this page covers what a new user usually gets stuck on: checking what you downloaded, putting the binary on `PATH`, and confirming that it runs.

## The shell installer

```sh
curl -fsSL https://github.com/prikk-vcs/prikk/releases/latest/download/install.sh | sh
```

The script, in order:

- reads your OS and CPU architecture (`uname -s`, `uname -m`);
- downloads that platform's release archive and its `.sha256` file from the release page;
- checks the checksum (`sha256sum -c`, or `shasum -a 256 -c` on macOS) and **installs nothing if it fails**;
- puts `prikk` in `~/.local/bin` and the two licence files where [Licences](#licences) says;
- if that directory is not on `PATH`, appends one marked block to `~/.bashrc` (bash) or `~/.zshrc` (zsh). **It never creates a startup file**: when the file is missing, or your shell is another one, it prints the `export PATH=...` line for you to add and writes nothing.

It prints, when it finishes, what a checksum does and does not prove: see [Verify the checksum](#verify-the-checksum).

**Supported:** Linux (`x86_64`, `aarch64`) and macOS on Apple Silicon. There is no prebuilt binary for Intel Macs or any other platform. On those the script refuses and names `cargo install prikk --locked`. On Windows it refuses and names [the Windows installer](#the-windows-installer).

**Version and directory.** The latest release is the default. Pin one with `--version X.Y.Z` or `PRIKK_INSTALL_VERSION=X.Y.Z`, which is what a CI pipeline wants. Change the install directory with `--prefix DIR` or `PRIKK_INSTALL_DIR`. Through a pipe the flags follow `sh -s --`:

```sh
curl -fsSL https://github.com/prikk-vcs/prikk/releases/latest/download/install.sh | sh -s -- --version X.Y.Z
```

**Read it first, if you prefer:** `curl -fsSL <url> -o install.sh`, open it, then `sh install.sh`. It is one self-contained file.

**Running it again is safe.** It overwrites the binary with the same or the pinned version and does not add the `PATH` block twice.

**One caveat about the `PATH` block.** macOS Terminal starts a login shell, which reads `~/.bash_profile`, not `~/.bashrc`. The installer writes to `~/.bashrc` (or `~/.zshrc`) when that file exists, and says so when it runs. If your `~/.bash_profile` does not source `~/.bashrc`, add the `PATH` line there by hand, or add `. ~/.bashrc` to `~/.bash_profile`.

To remove it: [Uninstalling](#uninstalling).

## The Windows installer

```powershell
irm https://github.com/prikk-vcs/prikk/releases/latest/download/install.ps1 | iex
```

The script reads the architecture from Windows' own processor environment variables (`$env:PROCESSOR_ARCHITEW6432` when set, else `$env:PROCESSOR_ARCHITECTURE`), downloads that platform's release `.zip` and its `.sha256`, checks the checksum with `Get-FileHash` and **installs nothing if it fails**, and extracts `prikk.exe`, `LICENSE` and `THIRD-PARTY-NOTICES` to `%LOCALAPPDATA%\Programs\prikk`. If that directory is not on your user `PATH`, it adds it. Like the shell installer, it prints at the end what a checksum does not prove.

**`prikk.exe` is not code-signed, and Windows may warn or block it.**

**Supported:** `x64` Windows installs the x64 build. **ARM64 Windows** installs the x64 build too, which runs under Windows' x64 emulation. Any other architecture refuses and names the manual `.zip` download and `cargo install prikk --locked`.

**Version and directory.** Environment variables only, set before the one-liner: `PRIKK_INSTALL_VERSION=X.Y.Z` and `PRIKK_INSTALL_DIR=<path>`. There are no flags, because `irm | iex` runs the script as if typed at the prompt and cannot forward arguments.

**The `PATH` change.** The installer adds its directory to your **user** `PATH` (never the machine's), without asking, as `install.sh` does for its startup file. It writes a marker file in the install directory to record that it made the change. `uninstall.ps1` removes the entry only when that marker says this installer added it, so a directory you had put on `PATH` yourself stays.

**Execution policy.** The one-line form is not subject to it: code piped into `Invoke-Expression` runs as if typed. If you save the script first (`irm <url> -o install.ps1`) and run the file, PowerShell's default policy will likely block it. Run `Unblock-File .\install.ps1` first, or `powershell -ExecutionPolicy Bypass -File install.ps1`.

**Running it again is safe.** It overwrites `prikk.exe` with the same or the pinned version and adds no second `PATH` entry.

To remove it: [Uninstalling](#uninstalling).

## Arch Linux (AUR)

Two packages, [`prikk`](https://aur.archlinux.org/packages/prikk) and [`prikk-bin`](https://aur.archlinux.org/packages/prikk-bin), are generated and pushed to the AUR by the release workflow for every tagged release. They are not hand-maintained.

**`prikk-bin`** installs the prebuilt binary and needs no key. Its PKGBUILD has no `validpgpkeys`: the checksum is all it checks, so it proves the package matches what the release published, not who published it. `paru -G prikk-bin` downloads the PKGBUILD for reading. Check that its `source_x86_64` and `source_aarch64` URLs point at `github.com/prikk-vcs/prikk/releases/download/`.

```sh
paru -S prikk-bin   # or: yay -S prikk-bin
```

**`prikk`** builds from the signed source tag and needs one step first: import the release key, with the command [Verify the tag](#verify-the-tag) uses.

```sh
curl -fsSL https://github.com/nabbisen.gpg | gpg --import
```

**This step is not optional.** AUR helpers cannot fetch the key for you, and it is on no public keyserver (neither `keys.openpgp.org` nor `keyserver.ubuntu.com` has it). Without the import, `makepkg` stops with "unknown public key". Then read the PKGBUILD before you build:

```sh
paru -G prikk   # downloads the PKGBUILD (and .SRCINFO) for reading; builds nothing
```

Check that `validpgpkeys` names `25757DA6CBF7022C4E14CCAC1B3066B87DB99A34` and that the `source=` line ends in `?signed`. Anyone with push access to the `prikk` package controls its text and could delete both, leaving no signature check. The signature protects the source only while the PKGBUILD is the one the release workflow pushed, so check those two fields before every build.

```sh
paru -S prikk   # or: yay -S prikk
```

`makepkg` verifies the tagged source against the imported key before building, and a tag whose signature does not verify never reaches `cargo build`. It accepts only a fingerprint listed in the PKGBUILD's own `validpgpkeys`: importing the wrong key cannot pass.

## Licences

Prikk is licensed under the Apache License 2.0. **Every release archive carries two licence files beside the binary:** `LICENSE` (prikk's own) and `THIRD-PARTY-NOTICES`. The notices name each crate linked into the binary (its version, SPDX licence expression and the targets that link it) and give the full text of its licence files. They are generated from the dependency graph and checked on every change.

The AUR packages install both files under `/usr/share/licenses/prikk/`. The installer scripts install both too:

- `install.sh` puts them in `<parent>/share/licenses/prikk` when the install directory is named `bin` **and `<parent>/share` already exists**. The default `~/.local/bin` on an ordinary system gives `~/.local/share/licenses/prikk`, as `/usr/bin` has `/usr/share/licenses/prikk`. Otherwise it puts them in `<install directory>/share/licenses/prikk`, so `--prefix ~/bin` makes no `~/share`. `--prefix` and `PRIKK_INSTALL_DIR` move them with the binary.
- `install.ps1` puts them in the install folder, beside `prikk.exe`.
- An archive from an older release may carry neither file: [what older releases left](../reference/release-compatibility.md#what-older-releases-left).

## Verify the checksum

Every release archive ships beside a `.sha256` file with its SHA-256 digest: `prikk-x86_64-unknown-linux-gnu.tar.gz` beside `prikk-x86_64-unknown-linux-gnu.tar.gz.sha256`. Download both into one directory and check from inside it, with the archive name for your platform.

**Linux:**

```sh
sha256sum -c prikk-x86_64-unknown-linux-gnu.tar.gz.sha256
```

**macOS** (no `sha256sum` by default; `shasum` reads the same file format):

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

This should print `True`. This exact command has not been run on a Windows machine. It makes the comparison `install.ps1` makes, on a lowercase hex digest in `sha256sum`'s format.

A passing checksum means the download was not damaged in transit. It does not show that the file is genuine, because whoever can replace an asset can replace its checksum too. In v0 one maintainer key signs every release tag ([how prikk releases](../reference/release-compatibility.md#how-prikk-releases)); to check a release against that key, see [Verify the tag](#verify-the-tag). The wider caveats are in [Release, Versioning, and Compatibility](../reference/release-compatibility.md#core-caveats).

## Verify the tag

Release tags are signed with the project's one maintainer key. Its fingerprint is:

    25757DA6CBF7022C4E14CCAC1B3066B87DB99A34

Fetch the key, then check the tag of the version you installed. The check runs in a clone of the repository, which an installed binary does not have:

```sh
curl -fsSL https://github.com/nabbisen.gpg | gpg --import
git clone https://github.com/prikk-vcs/prikk && cd prikk
git verify-tag --raw X.Y.Z 2>&1 | grep VALIDSIG   # X.Y.Z: the version `prikk --version` prints
```

`git verify-tag --raw` prints the `VALIDSIG` line on stderr, hence `2>&1`. Its **last field** must equal the fingerprint above; that is the check. The warning *"This key is not certified with a trusted signature"* is expected unless you have certified the key yourself (`gpg --lsign-key`).

**The tag covers the source at the tagged commit.** The release binaries are built from that tag by the release workflow and are **not signed**, so the tag does not cover them. A checksum detects a damaged download, not a substituted one.

## Build from source

Prebuilt archives cover `x86_64` and `aarch64` Linux, `aarch64` macOS, and `x86_64` Windows. Anywhere else, build it yourself. There is no separate porting step:

```sh
cargo install prikk --locked   # from crates.io, and puts it on PATH for you
```

**Keep `--locked`.** Without it Cargo ignores the `Cargo.lock` that ships with the crate and takes the newest compatible version of every dependency, a set that was never tested together with this release.

Or from a clone, which is also what you want when working on prikk itself:

```sh
git clone https://github.com/prikk-vcs/prikk
cd prikk
cargo build -p prikk --release --locked   # binary at target/release/prikk
```

### Other Linux architectures

**Fully supported.** Nothing in prikk is gated on CPU architecture, only on the operating system, so any architecture Rust targets on Linux builds and runs with no reduction in capability.

### FreeBSD, OpenBSD, and other platforms

**They build, but they are read-only.** Prikk compiles for FreeBSD, and nothing in it is OpenBSD-specific, so the same holds there. **Repository mutation is refused at runtime on any platform other than Linux, macOS and Windows:**

```
error: i/o error: repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities
```

`init`, `commit` and `seal` do not work there. Reading an existing repository does: `verify`, `log`, `status`, `doctor` and the other read-only commands.

**This is a review boundary, not a technical one.** FreeBSD has the filesystem primitives prikk's POSIX path uses. What it lacks is a durability implementation anyone has reviewed, or CI that exercises one, and prikk refuses rather than write history through a path nobody has audited. Writing on those platforms is not built. [Platform Support](../reference/platform-support.md) says what each supported platform guarantees, including two narrower guarantees on Windows.

## Put the binary on `PATH`

`cargo binstall` and `cargo install` place the binary in Cargo's own bin directory (`~/.cargo/bin` on Linux and macOS), which is normally on `PATH` once Rust is installed.

For a direct download, move the extracted `prikk` (`prikk.exe` on Windows) into a directory already on your `PATH` (`~/.local/bin` is a common choice on Linux and macOS, if it is there), or add the directory you put it in to `PATH`.

## Confirm it worked

```sh
prikk --version
```

prints the version you installed:

```
prikk <version>
```

Check that `<version>` matches the release you downloaded. If the shell says "command not found", the binary is not on `PATH` yet.

## Next: Tutorial

Installing configures no signing keys. [First Run](first-run.md) makes them with one command, `prikk setup`. The [Tutorial](tutorial.md) goes from an empty directory to a sealed, verified commit one command at a time, key setup included. [Security and Signing Setup](security-setup.md) covers real key handling.

## Uninstalling

```sh
curl -fsSL https://github.com/prikk-vcs/prikk/releases/latest/download/uninstall.sh | sh
```

```powershell
irm https://github.com/prikk-vcs/prikk/releases/latest/download/uninstall.ps1 | iex
```

Each script removes exactly what its installer added and nothing else: the binary, the two licence files, and the `PATH` entry. Neither touches a repository's own `.prikk` directory or your key directory ([where your keys live](first-run.md#where-your-keys-live)); delete those yourself if you do not want that history or those keys kept.

**`uninstall.sh`:**

- Name the directory you installed to, with `--prefix` (`curl -fsSL <url> | sh -s -- --prefix /custom/path`) or `PRIKK_INSTALL_DIR=/custom/path`. Both at once are accepted only when they agree.
- It refuses, and removes nothing, when `--prefix` has no value or an empty one, when `--prefix` and `PRIKK_INSTALL_DIR` name different directories, and for any argument it does not recognize.
- It removes the marked block, with the one blank line the installer wrote above it, from whichever startup file has it. Unrelated lines and files in the same places stay.
- The startup file is rewritten in place, so its mode and any symlink to it (a dotfiles manager's layout) are kept. A file that did not end in a newline ends in one afterwards.
- A rewrite can be cut short, so a copy `<file>.prikk-uninstall-backup` stays beside the file until the rewrite has finished. If the uninstall stops in between, the copy stays and the message names it and the `cp -p` command that puts it back. A later uninstall refuses to run until you remove the copy.

**`uninstall.ps1`:**

- If you installed with a custom `PRIKK_INSTALL_DIR`, set the same value before you run it.
- It takes no arguments and refuses any it is given.
- It also removes the marker file, the install directory if it is then empty, and the `PATH` entry, the last only if the marker says the installer's own run added it.

**Afterwards the file system is as it was**, with one exception: the install directory itself, which `install.sh` makes if it is missing, stays (`install.ps1`'s folder goes when empty). The directories `install.sh` made for the licence files go too, each only when empty and only after the one below it went: `prikk`, then `licenses`, and, when they were put inside the install directory, `share`. The `share` that existed before is never removed. One corner the script cannot see: a `licenses` directory that was already there and empty goes with `prikk`.

By hand: delete the binary and the licence files, and remove `.prikk` from any repository whose history you do not want kept.

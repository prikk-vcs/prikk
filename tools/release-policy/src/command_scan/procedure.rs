//! Structural extraction for governed shell and workflow procedures.

use super::{Scan, basename, inert_head, publication, rust_policy, scan_mode, workflow_keys};

pub(super) fn allowed(tokens: &[String], index: usize, head: &str) -> bool {
    let tail = tokens.get(index + 1..).unwrap_or_default();
    match basename(head) {
        "cargo" => {
            rust_policy(tail)
                || publication(tail).is_some()
                || release_notes_procedure(tail)
                || generate_installer_procedure(tail)
                || generate_aur_procedure(tail)
                || ci_status_check_procedure(tail)
                || policy_gate_procedure(tail)
                || tail
                    .split_first()
                    .is_some_and(|(command, arguments)| cargo(command, arguments))
        }
        "mdbook" => tail == ["build"],
        // 0.53.0 step 1, item 2: `scripts/gates_test.py`, run by CI's own `policy` job
        // (`ci.yml`) so a broken `gates.py` turns CI red. `python3` can in principle execute
        // anything, so this gets the same exact-match treatment `tar`/`rustc`/`gh` already have
        // below, not blanket approval -- only this one, specific invocation is allowed.
        "python3" => {
            tail == ["scripts/gates_test.py"]
                || second_build_check(tail)
                // 0.63.0 S: the Linux build's remap step, one exact command line. It replaces `echo "RUSTFLAGS=$(python3 …)" >> "$GITHUB_ENV"`, whose `$(…)` the gate
                // could not read (an `echo`'s arguments are not looked at).
                || tail == ["scripts/reproducible_rustflags.py", "--github-env"]
                // 0.70.0 Series 5b-fix §2.4: the book check, one exact command line (builds the book, fails on an unclosed HTML tag in mdBook's output, then checks every fragment link
                // against the built pages). The workflow that runs it is `docs-pr.yml`.
                || tail == ["scripts/check-book.py", "--build", "docs"]
        }
        // 0.60.0 RB: the Linux targets' own build-info records. `cc` and `ld` are run only to print their versions into the build-info file of the
        // very target being packaged: one exact tail per target, never a blanket approval (`cc` can compile and run arbitrary programs under other
        // arguments, `ld` can write arbitrary files).
        "cc" | "ld" => version_into_linux_build_info(tail),
        "readelf" => comment_into_linux_build_info(tail),
        // DC-70, added per architect review (B1): `tar`, `rustc`, and `gh` can each execute
        // another program (tar via --to-command/-I, rustc via proc macros and build scripts,
        // gh as a general-purpose API client), so — unlike the inert set — they need an
        // exact-match entry, not blanket approval with any arguments.
        "tar" => tar(tail),
        // DC-87 Stage 2, criterion 7: `grep`/`sort`/`cat`/`diff` are all read-only text utilities
        // with no flag that invokes another program — unlike `tar`/`rustc`/`gh` above, none of
        // these needed the exact-match treatment for the reason those three did; they get it
        // anyway, per DC-70's own distinction (`inert_head` is reserved for commands that cannot
        // execute another program under *any* arguments — these four are read-only for the
        // specific arguments this workflow gives them, not unconditionally, so an exact-tail entry
        // is the more conservative choice even though a wider one could likely be justified).
        "grep" => tail == ["^block "],
        "sort" => {
            tail == [">", "../windows-object-ids.txt"] || tail == [">", "../linux-object-ids.txt"]
        }
        "cat" => tail == ["../windows-object-ids.txt"] || tail == ["../linux-object-ids.txt"],
        "diff" => tail == ["-u", "linux-object-ids.txt", "windows-object-ids.txt"],
        "rustc" => {
            tail == [
                "-vV",
                ">>",
                "dist/prikk-x86_64-unknown-linux-gnu.build-info.txt",
            ] || tail
                == [
                    "-vV",
                    ">>",
                    "dist/prikk-aarch64-unknown-linux-gnu.build-info.txt",
                ]
                // RFC 107 Stage 2: same shape, the two new targets' own build-info files.
                || tail
                    == [
                        "-vV",
                        ">>",
                        "dist/prikk-aarch64-apple-darwin.build-info.txt",
                    ]
                || tail
                    == [
                        "-vV",
                        ">>",
                        "dist/prikk-x86_64-pc-windows-msvc.build-info.txt",
                    ]
        }
        "gh" => gh_release_create(tail) || gh_release_download(tail),
        // RFC 107 Stage 2: the Windows package step's PowerShell cmdlets. Each is exact-match for
        // the same `tar`/`rustc`/`gh` reason -- `Copy-Item`, `Compress-Archive`, and the rest can
        // all reach outside `dist`/`stage` under some argument shape. Confirmed against the real
        // lexer before writing release.yml, not assumed to parse
        // (`RFC-107-stage-2-report-ruling-v1.md` §3): no pipe and no `$var = …` assignment appear
        // in any of these, since the lexer splits the former into separate commands and
        // unconditionally rejects the latter as a dynamic command head.
        "New-Item" => windows_new_item(tail),
        "Copy-Item" => windows_copy_item(tail),
        "Compress-Archive" => windows_compress_archive(tail),
        "Set-Content" => windows_set_content(tail),
        "Add-Content" => windows_add_content(tail),
        // Windows installer/uninstaller handoff v1 Part 6a, item 5: the new `windows-installer`
        // CI job's own test-invocation steps. `powershell`/`pwsh` can each execute arbitrary
        // script content, so -- like `tar`/`rustc`/`gh` above -- they need an exact-match tail,
        // not blanket approval; all the actual branching logic lives in
        // `scripts/windows-installer-test.ps1` itself, a `.ps1` file outside
        // `scannable_reference_file`'s scanned set, not in this workflow's own `run:` line.
        "powershell" => {
            windows_installer_test_powershell(tail) || windows_install_from_release_powershell(tail)
        }
        "pwsh" => windows_installer_test_pwsh(tail) || windows_install_from_release_pwsh(tail),
        // 0.54.0 step 3 Part 7a: `aur-build.yml`/`release.yml`'s new AUR packaging jobs.
        // `pacman`/`useradd`/`chown`/`su`/`gh` (release download)/`git` can each execute another
        // program (a package's own install scripts, a login shell, an arbitrary PKGBUILD, a
        // commit hook) under some argument shape, so -- like `tar`/`rustc`/`gh` above -- every one
        // gets an exact-match tail, never blanket approval.
        "pacman" => aur_pacman(tail),
        "useradd" => tail == ["-m", "builduser"],
        // The lexer's `token_separator` splits on `:` (outside quotes), so
        // "builduser:builduser" tokenizes as two separate tokens, not one -- confirmed directly
        // against the real scanner, not assumed, before settling on this tail shape.
        "chown" => tail == ["-R", "builduser", "builduser", "dist/aur"],
        "su" => aur_su(tail),
        "git" => aur_git(tail),
        // `rm -f ${{ github.workspace }}/key.pem` (0.54.0 step 3 Part 7a2 review, C2+C4): the
        // cleanup step's path changed from the bare relative `key.pem` to the absolute
        // `github.workspace`-qualified path C2 requires. The lexer does not evaluate GitHub
        // Actions' `${{ }}` expression syntax -- it is plain shell text to this scanner -- so the
        // expression tokenizes as its own pieces: `token_separator` splits on whitespace, leaving
        // "${{" and "github.workspace" and "}}/key.pem" as separate words, and `normalize_token`
        // then trims the matched `{`/`}` characters from each word's ends (the same trim that
        // reduces a trailing "." elsewhere in this file), leaving "$", "github.workspace", and
        // "/key.pem" -- confirmed directly against the real scanner, not assumed.
        "rm" => tail == ["-f", "$", "github.workspace", "/key.pem"],
        _ => inert_head(head),
    }
}

fn windows_installer_test_powershell(tail: &[String]) -> bool {
    tail == [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        "scripts/windows-installer-test.ps1",
        "-DistDir",
        "dist",
    ]
}

fn windows_installer_test_pwsh(tail: &[String]) -> bool {
    tail == [
        "-NoProfile",
        "-File",
        "scripts/windows-installer-test.ps1",
        "-DistDir",
        "dist",
    ]
}

/// 0.54.1: `windows-install-from-release.yml`'s own install/verify/uninstall steps, under Windows
/// PowerShell 5.1. `irm … | iex` is opaque execution by this project's own design (DC-70 B1) --
/// like `su builduser -c "curl … | gpg --import"` (`aur_su`, below), everything after
/// `-Command`/`-File` is pinned as one exact string per invocation, the scanner never parsing what
/// is inside it. The install invocation also wraps the documented one-line form in
/// `Start-Transcript`/`Stop-Transcript` so a later step can confirm whether the ARM64 emulation
/// line appeared in its output (`windows-install-from-release-verify.ps1` reads the file); the
/// uninstall invocation needs no such wrapping and stays exactly the bare documented line.
fn windows_install_from_release_powershell(tail: &[String]) -> bool {
    tail == [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        "Start-Transcript -Path install-output.log | Out-Null; irm https://github.com/prikk-vcs/prikk/releases/latest/download/install.ps1 | iex; Stop-Transcript | Out-Null",
    ] || tail
        == [
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            "irm https://github.com/prikk-vcs/prikk/releases/latest/download/uninstall.ps1 | iex",
        ]
        || tail
            == [
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "scripts/windows-install-from-release-verify.ps1",
                "-Mode",
                "PostInstall",
            ]
        || tail
            == [
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "scripts/windows-install-from-release-verify.ps1",
                "-Mode",
                "PostUninstall",
            ]
}

/// Same four invocations as `windows_install_from_release_powershell`, under PowerShell 7 -- no
/// `-ExecutionPolicy Bypass`, the same omission `windows_installer_test_pwsh` already makes for
/// the identical reason (pwsh's own default execution policy already permits this).
fn windows_install_from_release_pwsh(tail: &[String]) -> bool {
    tail == [
        "-NoProfile",
        "-Command",
        "Start-Transcript -Path install-output.log | Out-Null; irm https://github.com/prikk-vcs/prikk/releases/latest/download/install.ps1 | iex; Stop-Transcript | Out-Null",
    ] || tail
        == [
            "-NoProfile",
            "-Command",
            "irm https://github.com/prikk-vcs/prikk/releases/latest/download/uninstall.ps1 | iex",
        ]
        || tail
            == [
                "-NoProfile",
                "-File",
                "scripts/windows-install-from-release-verify.ps1",
                "-Mode",
                "PostInstall",
            ]
        || tail
            == [
                "-NoProfile",
                "-File",
                "scripts/windows-install-from-release-verify.ps1",
                "-Mode",
                "PostUninstall",
            ]
}

fn windows_new_item(tail: &[String]) -> bool {
    // The lexer trims trailing punctuation from tokens (`normalize_token`, the same rule that
    // reduces `tar`'s trailing `.` argument elsewhere in this file) -- "stage," lexes as "stage",
    // not "stage,", confirmed directly rather than assumed from the comma's presence in the
    // source line.
    tail == ["-ItemType", "Directory", "-Force", "-Path", "stage", "dist"]
}

fn windows_copy_item(tail: &[String]) -> bool {
    tail == [
        "target/x86_64-pc-windows-msvc/release/prikk.exe",
        "stage/prikk.exe",
    ] || tail == ["LICENSE", "stage/LICENSE"]
        || tail == ["THIRD-PARTY-NOTICES", "stage/THIRD-PARTY-NOTICES"]
}

/// The two Linux targets' build-info files, as `release.yml` writes them.
const LINUX_BUILD_INFO: [&str; 2] = [
    "dist/prikk-x86_64-unknown-linux-gnu.build-info.txt",
    "dist/prikk-aarch64-unknown-linux-gnu.build-info.txt",
];

/// `cc --version >> dist/prikk-<linux triple>.build-info.txt` and the same for `ld`: the C toolchain the binary was linked with (0.60.0 RB).
fn version_into_linux_build_info(tail: &[String]) -> bool {
    LINUX_BUILD_INFO
        .iter()
        .any(|file| tail == ["--version", ">>", file])
}

/// `readelf -p .comment stage/prikk >> dist/prikk-<linux triple>.build-info.txt`: the shipped binary's own compiler and linker lines (0.61.0 Series 1 part 6).
/// `readelf` only reads a file, but it is accepted in this one form, the file named, the output going to a build-info file.
fn comment_into_linux_build_info(tail: &[String]) -> bool {
    LINUX_BUILD_INFO
        .iter()
        .any(|file| tail == ["-p", ".comment", "stage/prikk", ">>", file])
}

/// `python3 scripts/second_build_check.py <triple> dist/prikk-<triple>.build-info.txt`, for the two Linux triples, the file named after its own triple.
fn second_build_check(tail: &[String]) -> bool {
    ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"]
        .iter()
        .any(|triple| {
            tail == [
                "scripts/second_build_check.py",
                triple,
                &format!("dist/prikk-{triple}.build-info.txt"),
            ]
        })
}

fn windows_compress_archive(tail: &[String]) -> bool {
    tail == [
        "-Path",
        "stage/prikk.exe",
        "stage/LICENSE",
        "stage/THIRD-PARTY-NOTICES",
        "-DestinationPath",
        "dist/prikk-x86_64-pc-windows-msvc.zip",
    ]
}

/// Two shapes: the build-info `target:` line, and the checksum line. The checksum value is a
/// `$(...)` subexpression embedded inside the quoted `-Value` string, not a bare unquoted one --
/// the lexer's quote-tracking keeps the whole thing as a single token this way, confirmed directly
/// (an earlier, unquoted-parenthesized attempt split into multiple commands the same way a pipe
/// does). The two literal spaces before the filename match `sha256sum`'s own output shape exactly
/// (`RFC-107-stage-2-implementation-ruling-v1.md` §1).
fn windows_set_content(tail: &[String]) -> bool {
    tail == [
        "-Path",
        "dist/prikk-x86_64-pc-windows-msvc.build-info.txt",
        "-Value",
        "target: x86_64-pc-windows-msvc",
    ] || tail
        == [
            "-Path",
            "dist/prikk-x86_64-pc-windows-msvc.zip.sha256",
            "-Value",
            "$((Get-FileHash dist/prikk-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLower())  prikk-x86_64-pc-windows-msvc.zip",
            "-NoNewline",
        ]
}

fn windows_add_content(tail: &[String]) -> bool {
    let path = "dist/prikk-x86_64-pc-windows-msvc.build-info.txt";
    tail == ["-Path", path, "-Value", "commit: $env:GITHUB_SHA"]
        || tail
            == [
                "-Path",
                path,
                "-Value",
                "ref: $env:GITHUB_REF_TYPE $env:GITHUB_REF_NAME",
            ]
        || tail
            == [
                "-Path",
                path,
                "-Value",
                "build: cargo build -p prikk --release --target x86_64-pc-windows-msvc --locked",
            ]
}

fn tar(tail: &[String]) -> bool {
    tail == [
        "-C",
        "stage",
        "-czf",
        "dist/prikk-x86_64-unknown-linux-gnu.tar.gz",
        "prikk",
        "LICENSE",
        "THIRD-PARTY-NOTICES",
    ] || tail
        == [
            "-C",
            "stage",
            "-czf",
            "dist/prikk-aarch64-unknown-linux-gnu.tar.gz",
            "prikk",
            "LICENSE",
            "THIRD-PARTY-NOTICES",
        ]
        // RFC 107 Stage 2: macOS's package step, identical shape to the two Linux targets above.
        || tail
            == [
                "-C",
                "stage",
                "-czf",
                "dist/prikk-aarch64-apple-darwin.tar.gz",
                "prikk",
                "LICENSE",
                "THIRD-PARTY-NOTICES",
            ]
        // DC-71 B2 ruling: the CI fixture round-trip through tar, not the artifact zip, which
        // does not preserve empty directories — create on the fixture job, extract on the
        // conformance job. The lexer's sentence-trailing-period trim (normalize_token) reduces
        // tar's literal "." (current directory) argument to an empty, dropped token, so the
        // create form's tail is four elements, not five — confirmed against the tokenizer, not
        // assumed from the shell source.
        || tail == ["-czf", "fixture-repo.tar.gz", "-C", "fixture-repo"]
        || tail == ["-xzf", "fixture-repo.tar.gz", "-C", "fixture-repo"]
        // DC-87 Stage 2, criterion 7: the same create/extract round-trip as the fixture-repo pair
        // above, for the Windows-mutated repository handed from windows-mutate to
        // verify-cross-platform-history.
        || tail == ["-czf", "windows-mutated-repo.tar.gz", "-C", "fixture-repo"]
        || tail == ["-xzf", "windows-mutated-repo.tar.gz", "-C", "windows-repo"]
        // RFC 115/DC-89: the same create/extract round-trip, for the receiver's own repository
        // handed from receiver-prepare to receiver-accept across the cross-host sync exchange --
        // it must survive the same tar-not-zip transport as the fixture and the Windows-mutated
        // repository above, for the identical DC-71 B2 reason (empty directories).
        || tail == ["-czf", "receiver-repo.tar.gz", "-C", "receiver-repo"]
        || tail == ["-xzf", "receiver-repo.tar.gz", "-C", "receiver-repo"]
}

/// `gh release create $TAG <assets...> --repo prikk-vcs/prikk --title $TAG --notes-file <path>`.
/// The release tag cannot be enumerated in advance the way `cargo build`'s two targets are, so
/// this matches on shape instead: every other token is a fixed literal, and the two `$TAG`
/// positions (the release identifier and its title) must be the identical token, whatever it is.
fn gh_release_create(tail: &[String]) -> bool {
    let [
        action,
        subcommand,
        tag,
        assets @ ..,
        repo_flag,
        repo,
        title_flag,
        title,
        notes_flag,
        notes,
    ] = tail
    else {
        return false;
    };
    action == "release"
        && subcommand == "create"
        && assets
            == [
                "dist/*.tar.gz",
                "dist/*.tar.gz.sha256",
                "dist/*.zip",
                "dist/*.zip.sha256",
                "dist/*.build-info.txt",
                // Universal installer/uninstaller handoff v1 §4.1: install.sh/uninstall.sh and
                // their checksums, generated the same way and by the same job as everything
                // else in this glob list.
                "dist/*.sh",
                "dist/*.sh.sha256",
                // Windows installer/uninstaller handoff v1 Part 6a, item 1: install.ps1/
                // uninstall.ps1 and their checksums, generated and checksummed by the same
                // "Generate installer scripts"/"Checksum installer scripts" steps as the `.sh`
                // pair above.
                "dist/*.ps1",
                "dist/*.ps1.sha256",
            ]
        && repo_flag == "--repo"
        && repo == "prikk-vcs/prikk"
        && title_flag == "--title"
        && title == tag
        && notes_flag == "--notes-file"
        && notes == "release-notes.md"
}

/// `cargo run -p prikk-release-policy --locked -- release-notes $TAG dist > release-notes.md`.
/// RFC 107 Stage 1. Mirrors `gh_release_create`'s shape-matching for the same reason: the release
/// tag cannot be enumerated in advance, so every other token is fixed and the tag is free to vary.
/// A dedicated matcher rather than widening `rust_policy` -- that helper pins the literal `check`
/// subcommand `reference-check` uses to verify what the docs advertise
/// (`RFC-107-stage-1-report-ruling-v1.md` §1), and widening a shared predicate as a side effect of
/// an unrelated procedure is how allowlists rot.
fn release_notes_procedure(tail: &[String]) -> bool {
    tail == [
        "run",
        "-p",
        "prikk-release-policy",
        "--locked",
        "--",
        "release-notes",
        "$TAG",
        "dist",
        ">",
        "release-notes.md",
    ]
}

/// `cargo run -p prikk-release-policy --locked -- ci-status-check "$REPO" "$SHA"` (RFC 160 §9 D3). Mirrors
/// `release_notes_procedure`'s shape-matching for the same reason: the repository is fixed (always this project's own), but the
/// commit sha varies with every tag, so `$SHA` is the one free-varying token -- `$REPO`, like `$TAG` above, is a shell variable
/// this job's own `env:` sets from a GitHub Actions expression, never a literal `${{ }}` in the command line itself.
fn ci_status_check_procedure(tail: &[String]) -> bool {
    tail == [
        "run",
        "-p",
        "prikk-release-policy",
        "--locked",
        "--",
        "ci-status-check",
        "$REPO",
        "$SHA",
    ]
}

/// `cargo run -p prikk-release-policy --locked -- generate-installer dist`. Universal
/// installer/uninstaller handoff v1 §4.1: no free-varying token here (unlike
/// `release_notes_procedure`'s tag) -- the output directory is always the fixed `dist`, so this is
/// a literal exact match rather than a shape match.
fn generate_installer_procedure(tail: &[String]) -> bool {
    tail == [
        "run",
        "-p",
        "prikk-release-policy",
        "--locked",
        "--",
        "generate-installer",
        "dist",
    ]
}

/// `gh release download $TAG --dir dist --repo prikk-vcs/prikk --pattern *.tar.gz --pattern
/// *.tar.gz.sha256` (`aur-build.yml`'s dry-run / existing-release path, 0.54.0 step 3 Part 7a):
/// mirrors `gh_release_create`'s own shape-matching -- every token fixed except the one free-
/// varying `$TAG`, required identical to itself since there is only one position here (unlike
/// `gh_release_create`'s tag-and-title pair).
fn gh_release_download(tail: &[String]) -> bool {
    tail == [
        "release",
        "download",
        "$TAG",
        "--dir",
        "dist",
        "--repo",
        "prikk-vcs/prikk",
        "--pattern",
        "*.tar.gz",
        "--pattern",
        "*.tar.gz.sha256",
    ]
}

/// `cargo run -p prikk-release-policy --locked -- generate-aur $TAG dist` (`aur-build.yml`, 0.54.0
/// step 3 Part 7a): mirrors `release_notes_procedure`'s own shape-matching for the identical
/// reason -- the release tag cannot be enumerated in advance, so every other token is fixed and
/// the tag is free to vary.
fn generate_aur_procedure(tail: &[String]) -> bool {
    tail == [
        "run",
        "-p",
        "prikk-release-policy",
        "--locked",
        "--",
        "generate-aur",
        "$TAG",
        "dist",
    ]
}

/// `pacman -Syu --noconfirm --needed base-devel git rust gnupg github-cli` (`aur-build.yml`'s one
/// root-level dependency-install step, 0.54.0 step 3 Part 7a). No free-varying token -- the
/// package set this job needs is fixed, so this is a literal exact match, like
/// `generate_installer_procedure`'s.
fn aur_pacman(tail: &[String]) -> bool {
    tail == [
        "-Syu",
        "--noconfirm",
        "--needed",
        "base-devel",
        "git",
        "rust",
        "gnupg",
        "github-cli",
    ]
}

/// `su builduser -c "<command>"` (`aur-build.yml`, 0.54.0 step 3 Part 7a): five exact invocations,
/// one per build-user step this job runs (import the maintainer key, then `--printsrcinfo` and a
/// real build for each of `prikk`/`prikk-bin`). The quoted `-c` argument is one opaque token to
/// this scanner either way (`lexer.rs`'s quote-tracking does not recurse into a double-quoted
/// string's own contents) -- exact-matching the whole string, the same treatment
/// `windows_set_content` already gives a `$(...)`-embedded PowerShell subexpression of comparable
/// complexity, is what keeps the full command text reviewable in this file's own diff, even though
/// the scanner itself does not parse what is inside the quotes.
fn aur_su(tail: &[String]) -> bool {
    tail == [
        "builduser",
        "-c",
        "curl -fsSL https://github.com/nabbisen.gpg | gpg --import",
    ] || tail
        == [
            "builduser",
            "-c",
            "makepkg -D dist/aur/prikk --printsrcinfo > dist/aur/prikk/.SRCINFO",
        ]
        || tail == ["builduser", "-c", "makepkg -D dist/aur/prikk --noconfirm"]
        || tail
            == [
                "builduser",
                "-c",
                "makepkg -D dist/aur/prikk-bin --printsrcinfo > dist/aur/prikk-bin/.SRCINFO",
            ]
        || tail
            == [
                "builduser",
                "-c",
                "makepkg -D dist/aur/prikk-bin --noconfirm",
            ]
}

/// `git clone`/`git -C <dir> add|diff|push`, plus `git -c user.name=... -c user.email=... -C <dir>
/// commit` (`release.yml`'s `aur-push` job, 0.54.0 step 3 Part 7a, commit shape updated in Part
/// 7a2 per review condition C3): ten exact invocations, written out per package
/// (`aur-prikk`/`aur-prikk-bin`) in full rather than templated, the same DC-70 B1 precedent
/// `tar`'s own per-target entries above follow. The one free-varying token is `$TAG`, inside each
/// commit message, matched literally the same way `release_notes_procedure`'s `$TAG` is.
fn aur_git(tail: &[String]) -> bool {
    // The lexer's `token_separator` splits on `:` (outside quotes), so `ssh://aur@...` tokenizes
    // as "ssh" then "//aur@..." -- two tokens, not one -- confirmed directly against the real
    // scanner, not assumed, before settling on this tail shape.
    tail == [
        "clone",
        "ssh",
        "//aur@aur.archlinux.org/prikk.git",
        "aur-prikk",
    ] || tail
        == [
            "clone",
            "ssh",
            "//aur@aur.archlinux.org/prikk-bin.git",
            "aur-prikk-bin",
        ]
        || tail == ["-C", "aur-prikk", "add", "PKGBUILD", ".SRCINFO"]
        || tail == ["-C", "aur-prikk-bin", "add", "PKGBUILD", ".SRCINFO"]
        || tail == ["-C", "aur-prikk", "diff", "--cached", "--quiet"]
        || tail == ["-C", "aur-prikk-bin", "diff", "--cached", "--quiet"]
        // `-c user.name=... -c user.email=... -C <dir> commit -m <message>` (0.54.0 step 3 Part
        // 7a2 review, C3): identity passed per-invocation, not through a prior global
        // `git config` call, because the runner carries no git identity and a plain `git commit`
        // exits 128 ("Author identity unknown"). The owner chose the identity 2026-10-22: `prikk
        // release workflow <19984221+nabbisen@users.noreply.github.com>`.
        //
        // Each `-c key=value` is one token, not two or three: the lexer attaches everything from
        // `user.` up to the closing quote to a single token with no separator in between,
        // including the space inside `"prikk release workflow"` (quotes are stripped, not token
        // boundaries) -- confirmed directly against the real scanner (`command_scan::tests`)
        // before settling on this shape, the same empirical approach the `:`-splitting
        // discoveries elsewhere in this file used.
        || tail
            == [
                "-c",
                "user.name=prikk release workflow",
                "-c",
                "user.email=19984221+nabbisen@users.noreply.github.com",
                "-C",
                "aur-prikk",
                "commit",
                "-m",
                "prikk $TAG",
            ]
        || tail
            == [
                "-c",
                "user.name=prikk release workflow",
                "-c",
                "user.email=19984221+nabbisen@users.noreply.github.com",
                "-C",
                "aur-prikk-bin",
                "commit",
                "-m",
                "prikk-bin $TAG",
            ]
        || tail == ["-C", "aur-prikk", "push"]
        || tail == ["-C", "aur-prikk-bin", "push"]
}

/// RFC 141 §2.4, closed: the five steps (0.57.0 item 5 added `notices-check`) CI's `policy` job must run, each as one whole `run:` script
/// in `.github/workflows/ci.yml`. `policy_gate_procedure` below only *permits* them, so without this
/// list any one could be deleted from the job and no gate would notice; `boundary-check` now
/// requires every one and names the one missing.
pub(crate) const REQUIRED_CI_POLICY_STEPS: [&str; 5] = [
    "cargo run --locked -p prikk-release-policy -- check",
    "cargo run --locked -p prikk-release-policy -- boundary-check",
    "cargo run --locked -p prikk-release-policy -- reference-check",
    "cargo run --locked -p prikk-release-policy -- size-check",
    "cargo run --locked -p prikk-release-policy -- notices-check",
];

/// Every `run:` script in a workflow, as the scanner extracts it -- the same parse the procedure
/// allowlist reads, so a step the required list finds is a step the allowlist has classified.
pub(crate) fn yaml_run_scripts(text: &str) -> Result<Vec<String>, &'static str> {
    Ok(yaml_scripts(text)?
        .into_iter()
        .map(|(_, script)| script)
        .collect())
}

/// [`yaml_run_scripts`] with the (0-based) line of each script's `run:` key, so a finding can name the step it is in. The same parse, not a second one.
pub(crate) fn yaml_run_scripts_at(text: &str) -> Result<Vec<(usize, String)>, &'static str> {
    yaml_scripts(text)
}

/// RFC 141 increment 4: CI's `policy` job runs the three gates besides `check` (which `rust_policy`
/// already accepts) in the invocation form EXECUTION-ORDER §6 rule 9 names. Exact match, no flag
/// and no other subcommand -- `boundary-check --graph` is a read-only report, not a gate step, and
/// is refused here like anything else the job does not spell.
fn policy_gate_procedure(tail: &[String]) -> bool {
    let [run, locked, package_flag, package, separator, gate] = tail else {
        return false;
    };
    run == "run"
        && locked == "--locked"
        && package_flag == "-p"
        && package == "prikk-release-policy"
        && separator == "--"
        && matches!(
            gate.as_str(),
            "boundary-check" | "reference-check" | "size-check" | "notices-check"
        )
}

fn cargo(command: &str, arguments: &[String]) -> bool {
    match command {
        "fmt" => arguments == ["--check"] || arguments == ["--all", "--", "--check"],
        "test" => {
            arguments == ["--workspace"]
                || arguments == ["--workspace", "--locked"]
                // DC-87 Stage 2, fourth CI run: windows-mutation/macos-mutation's own Test step,
                // spelled out exactly (DC-70 B1 precedent) -- `--no-fail-fast` so one Windows/macOS
                // failure doesn't hide every failure behind it in the same run.
                || arguments == ["--workspace", "--locked", "--no-fail-fast"]
                // DC-81: the macOS CI job's NFR-PERF-01 data-collection step, spelled out exactly
                // (DC-70 B1 precedent — never widened to accept an arbitrary name/flag set after
                // `--`). Runs exactly one `#[ignore]`d test by name; it is not a gate.
                || arguments
                    == [
                        "--workspace",
                        "--locked",
                        "--",
                        "measure_directory_sync_fsync_vs_fcntl_fullfsync",
                        "--ignored",
                        "--nocapture",
                    ]
        }
        "clippy" => {
            arguments
                == [
                    "--workspace",
                    "--all-targets",
                    "--all-features",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ]
        }
        // DC-71: CI must populate the cache for every target before the boundary check runs
        // `cargo metadata --locked --offline`. `fetch` downloads only; it cannot publish.
        "fetch" => arguments == ["--locked"],
        "check" => arguments == ["--workspace", "--all-targets", "--locked"],
        // RFC 126 §4: `ci.yml`'s doc-lint gate. The `-D rustdoc::private_intra_doc_links` lint
        // travels via the step's own `RUSTDOCFLAGS` env var, not a `--` passthrough on this line
        // (`cargo doc` has no such passthrough, unlike `clippy`/`test`) -- so the scanned command
        // itself stays exactly this, with no trailing flags to spell out here.
        "doc" => arguments == ["--workspace", "--no-deps"],
        // RFC 126 §3: `security-audit.yml`'s scheduled job. Deliberately bare -- no `--no-fetch`,
        // since fetching a current advisory database is this job's entire reason to run on a
        // schedule rather than relying on whatever the standing local gate's own `--no-fetch`
        // invocation last saw.
        "audit" => arguments.is_empty(),
        "build" => {
            arguments == ["--workspace", "--locked"]
                // DC-70: release.yml's two per-target release-binary builds, spelled out in
                // full rather than templated, so each is an exact, reviewable entry.
                || arguments
                    == [
                        "-p",
                        "prikk",
                        "--release",
                        "--target",
                        "x86_64-unknown-linux-gnu",
                        "--locked",
                    ]
                || arguments
                    == [
                        "-p",
                        "prikk",
                        "--release",
                        "--target",
                        "aarch64-unknown-linux-gnu",
                        "--locked",
                    ]
                // RFC 107 Stage 2: the two new release-binary builds, same exact-entry shape.
                || arguments
                    == [
                        "-p",
                        "prikk",
                        "--release",
                        "--target",
                        "aarch64-apple-darwin",
                        "--locked",
                    ]
                || arguments
                    == [
                        "-p",
                        "prikk",
                        "--release",
                        "--target",
                        "x86_64-pc-windows-msvc",
                        "--locked",
                    ]
                // DC-71: ci.yml's read-only-fixture jobs build only the prikk binary, debug
                // profile, on whichever platform the job runs.
                || arguments == ["-p", "prikk", "--locked"]
        }
        "install" => {
            arguments
                == [
                    "mdbook",
                    "--no-default-features",
                    "--features",
                    "search",
                    "--vers",
                    "^0.5",
                    "--locked",
                ]
                // DC-77: docs.yml's mdbook-mermaid install, so Mermaid diagrams render as
                // pictures rather than code blocks. Exact match only — this arm accepts exactly
                // this vector, not `mdbook-mermaid` with any arguments (DC-70 B1 precedent).
                || arguments == ["mdbook-mermaid", "--vers", "^0.17", "--locked"]
                // RFC 126 §3: security-audit.yml's own install step. `cargo-audit` is not
                // preinstalled on GitHub runners; installing the tool directly (rather than a
                // third-party `audit-check`-style action) was the handoff's own explicit ruling.
                || arguments == ["cargo-audit", "--locked"]
        }
        _ => false,
    }
}

pub(crate) fn shell(text: &str) -> Scan {
    scan_mode(text, true)
}

pub(crate) fn yaml(text: &str) -> Scan {
    match yaml_scripts(text) {
        Ok(scripts) => {
            let mut result = Scan::default();
            for (_, script) in scripts {
                let scanned = scan_mode(&script, true);
                result.invocations.extend(scanned.invocations);
                result.errors.extend(scanned.errors);
            }
            result
        }
        Err(error) => Scan {
            invocations: Vec::new(),
            errors: vec![error],
        },
    }
}

/// Every `run:` script, and a refusal for a workflow that holds a `run` key the parse did not read (0.63.0 Series 1c). The key finder
/// ([`workflow_keys`]) reads every form of a key; a `run` key it finds on a line where this parse read fewer is a step the allowlist
/// never saw (a flow-sequence step, `steps: [ { run: ... } ]`), so the workflow is refused as a whole, not read in part.
fn yaml_scripts(text: &str) -> Result<Vec<(usize, String)>, &'static str> {
    let (scripts, read) = yaml_scripts_read(text)?;
    let mut unread: std::collections::BTreeMap<usize, isize> = std::collections::BTreeMap::new();
    for (line, key) in workflow_keys(text)? {
        if key == "run" {
            *unread.entry(line).or_default() += 1;
        }
    }
    for line in read {
        *unread.entry(line).or_default() -= 1;
    }
    if unread.values().any(|count| *count > 0) {
        return Err("unread-yaml-run-key");
    }
    Ok(scripts)
}

/// The scripts, and the lines of the `run` keys the parse read (a script, or a `defaults: run:` mapping that holds none).
type ScriptsRead = (Vec<(usize, String)>, Vec<usize>);

fn yaml_scripts_read(text: &str) -> Result<ScriptsRead, &'static str> {
    let lines: Vec<&str> = text.lines().collect();
    let mut scripts = Vec::new();
    let mut read = Vec::new();
    let mut index = 0;
    while let Some(line) = lines.get(index) {
        let indent = indentation(line);
        let mapping = sequence_mapping(line.trim_start());
        let Some(value) = run_value(mapping)? else {
            index += 1;
            continue;
        };
        read.push(index);
        let value = value.trim();
        if value.is_empty() {
            if parent_key(&lines, index, indent) == Some("defaults") {
                index += 1;
                continue;
            }
            return Err("empty-yaml-run-scalar");
        }
        if value.starts_with('|') || value.starts_with('>') {
            let folded = value.starts_with('>');
            let (script, next) = block(&lines, index + 1, indent, folded);
            if script.is_empty() {
                return Err("empty-yaml-run-block");
            }
            scripts.push((index, script));
            index = next;
            continue;
        }
        scripts.push((index, scalar(value)?));
        index += 1;
    }
    Ok((scripts, read))
}

fn sequence_mapping(line: &str) -> &str {
    line.strip_prefix('-').map(str::trim_start).unwrap_or(line)
}

fn run_value(mapping: &str) -> Result<Option<&str>, &'static str> {
    if mapping.starts_with('{') {
        return flow_run_value(mapping);
    }
    let Ok((key, value)) = split_field(mapping) else {
        return Ok(None);
    };
    Ok((normalized_key(key) == "run").then_some(value))
}

fn flow_run_value(mapping: &str) -> Result<Option<&str>, &'static str> {
    let inner = mapping
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .ok_or("malformed-yaml-flow-mapping")?;
    let mut run = None;
    for field in flow_fields(inner)? {
        let (key, value) = split_field(field)?;
        if normalized_key(key) == "run" && run.replace(value.trim()).is_some() {
            return Err("duplicate-yaml-run-key");
        }
    }
    Ok(run)
}

fn normalized_key(key: &str) -> &str {
    key.trim().trim_matches(['\'', '"'])
}

fn parent_key<'a>(lines: &[&'a str], index: usize, child_indent: usize) -> Option<&'a str> {
    lines.get(..index)?.iter().rev().find_map(|line| {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || indentation(line) >= child_indent {
            return None;
        }
        split_field(sequence_mapping(trimmed))
            .ok()
            .map(|(key, _)| normalized_key(key))
    })
}

fn flow_fields(mapping: &str) -> Result<Vec<&str>, &'static str> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0_u32;
    for (index, character) in mapping.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote == Some('"') && character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active) = quote {
            if character == active {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.checked_sub(1).ok_or("malformed-yaml-flow-nesting")?,
            ',' if depth == 0 => {
                fields.push(mapping.get(start..index).unwrap_or_default());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    if quote.is_some() || escaped || depth != 0 {
        return Err("malformed-yaml-flow-mapping");
    }
    fields.push(mapping.get(start..).unwrap_or_default());
    Ok(fields)
}

fn split_field(field: &str) -> Result<(&str, &str), &'static str> {
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0_u32;
    for (index, character) in field.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote == Some('"') && character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active) = quote {
            if character == active {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.checked_sub(1).ok_or("malformed-yaml-flow-nesting")?,
            ':' if depth == 0 => {
                let key = field.get(..index).unwrap_or_default();
                let value = field
                    .get(index + character.len_utf8()..)
                    .unwrap_or_default();
                return Ok((key, value));
            }
            _ => {}
        }
    }
    Err("malformed-yaml-flow-field")
}

fn scalar(value: &str) -> Result<String, &'static str> {
    let value = value.trim_end_matches('}').trim_end();
    if value.starts_with(['|', '>']) {
        return Err("unsupported-inline-yaml-run");
    }
    if value.starts_with('"') || value.starts_with('\'') {
        return Err("unsupported-quoted-yaml-run-scalar");
    }
    Ok(value.to_owned())
}

fn block(lines: &[&str], mut index: usize, parent_indent: usize, folded: bool) -> (String, usize) {
    let mut output = String::new();
    while let Some(line) = lines.get(index) {
        if !line.trim().is_empty() && indentation(line) <= parent_indent {
            break;
        }
        if !output.is_empty() {
            output.push(if folded { ' ' } else { '\n' });
        }
        output.push_str(line.trim());
        index += 1;
    }
    (output, index)
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

#[cfg(test)]
#[path = "procedure/tests.rs"]
mod tests;

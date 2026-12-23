//! RFC 107 Stage 1: assemble a release's notes at publish time rather than restating facts in a
//! static file, which is what let the platform sentence in `.github/release-notes-template.md`
//! stay true for one release and false for the next two (`rfcs/accepted/107-release-distribution-\
//! surface.md` §0). Two pieces are derived, never hand-maintained:
//!
//! - **The version's own section**, extracted from `CHANGELOG.md`'s `## X.Y.Z — DATE` heading for
//!   the tag being released. A tag with no matching heading fails the release rather than
//!   publishing a page that says nothing (`RFC-107-stage-1-report-ruling-v1.md` §5).
//! - **The prebuilt-binary platform list**, derived from the `target:` field of every
//!   `*.build-info.txt` actually present in the publish job's `dist/` directory -- not from
//!   `release.yml`'s declared build matrix. **This is deliberate, not incidental**
//!   (`RFC-107-stage-1-report-ruling-v1.md` §2): the matrix is still a declaration, and a build job
//!   that silently produces nothing would leave it saying a target shipped when it did not.
//!   `dist/` is what is actually about to be published; deriving from it cannot make that same
//!   mistake one indirection removed. This is also why the grouping below classifies by operating
//!   system rather than assuming Linux-only: today's `dist/` holds only Linux artifacts, but a
//!   future `dist/` with macOS or Windows artifacts added by Stage 2 must produce a correct
//!   sentence without this module changing at all -- criterion 2's "impossible to reproduce, not
//!   merely fixed once."
//!
//! **The mutation-limit clause the previous static sentence carried is not reproduced here.** It
//! read *"repository mutation is Linux-only project-wide (DC-37), so this is not an
//! artifact-specific limitation"* -- true when written, false since 0.21.0, and carrying it forward
//! in derived form would still be defect 2 in gentler words on the release cut specifically to fix
//! it (`RFC-107-stage-1-report-ruling-v1.md` §4). The platform list states only what is true of the
//! artifacts themselves.
//!
//! **RFC 107 Stage 2** adds two things this module now does beyond deriving the platform sentence:
//! - **Per-artifact completeness**: every `.build-info.txt` in `dist_dir` must have its own archive
//!   and checksum sitting beside it, checked directly, not assumed from the build-info's own
//!   existence. Without this, a target whose archive extension the publish step's asset globs did
//!   not match (Windows' `.zip`, before `RFC-107-stage-2-report-ruling-v1.md` §5's fix) would be
//!   *described* as published by these notes while never actually being attached to the release --
//!   this RFC's own defect inverted: a true-looking claim about an artifact that is not there,
//!   rather than a false claim about a platform.
//! - **The macOS signing position**, stated in the same register as the standing release-authority
//!   section, derived from the same `dist/` scan rather than a static clause that could go stale the
//!   way the DC-37 one did if signing ever lands.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{Error, Result};

/// RFC 169 §3.1: the release key's fingerprint. One constant in this tool. A test pins it against `SECURITY.md` and
/// `docs/src/guide/install.md`, so a second typed copy cannot drift without the test failing.
pub(crate) const RELEASE_KEY_FINGERPRINT: &str = "25757DA6CBF7022C4E14CCAC1B3066B87DB99A34";

/// The one line every release's notes end with (RFC 169 §5 item 3): the fingerprint, and the command that checks the tag.
pub(crate) fn fingerprint_line(tag: &str) -> String {
    format!(
        "Release key {RELEASE_KEY_FINGERPRINT}: in a clone, `git verify-tag --raw {tag} 2>&1 | grep VALIDSIG` must end with \
         this fingerprint (SECURITY.md, \"Verifying a release\")."
    )
}

/// RFC 169 §3.1 and Addendum 1: says only what the mechanism gives. The tag covers the source; the binaries are built from
/// it and are not signed; a checksum detects a damaged download, not a substituted one.
/// The labels `release-build.yml` writes into a Linux `.build-info.txt` for the system's compiler and linker and for the binary's own `.comment` lines, and
/// that the page's sentence about the build-info names. **One list, two readers:** a test holds the workflow to it (each Linux packaging step writes each label,
/// and writes no other `system-` or `binary-` label) and holds the sentence to it (each label is named, in backticks), so neither can say what the other does not.
#[cfg(test)]
pub(crate) const BUILD_INFO_LABELS: [&str; 3] = ["system-cc:", "system-ld:", "binary-comment:"];

const RELEASE_AUTHORITY: &str = "## Release authority — read before relying on this release\n\
\n\
This release's tag is signed by the project's one maintainer key. The tag covers the source at the tagged commit. The\n\
binaries are built from that tag by the release workflow and are not signed. The checksum beside each asset detects a\n\
damaged download, not a substituted one. There is no second signer, no\n\
support window and no stability promise before 1.0. Verify what you obtain by content — see\n\
`prikk verify` and this project's\n\
[release-compatibility reference](https://prikk.org/docs/reference/release-compatibility.html).";

/// Assemble the full notes body for `tag`, reading `CHANGELOG.md` under `root` and scanning
/// `dist_dir` for `*.build-info.txt` files. Fails if either source cannot support the claim being
/// made, rather than falling back to prose.
pub(crate) fn assemble(root: &Path, tag: &str, dist_dir: &Path) -> Result<String> {
    let changelog = std::fs::read_to_string(root.join("CHANGELOG.md"))?;
    let section = changelog_section(&changelog, tag).ok_or_else(|| {
        Error::new(format!(
            "no CHANGELOG.md entry for {tag} -- expected a `## {tag} — DATE` heading"
        ))
    })?;
    let platforms = platform_paragraph(dist_dir)?;
    Ok(format!(
        "{section}\n\n{platforms}\n\n{RELEASE_AUTHORITY}\n\n{}\n",
        fingerprint_line(tag)
    ))
}

/// The version token is bounded on both sides -- `"## "` prefix, `" — "` suffix -- so a tag can
/// only match a heading that actually has both, never a legacy `## 0.1.0 PR-030`-style heading
/// (no em dash, no date) and never a prefix of a longer version string. Section content runs from
/// the line after the matched heading to the line before the next `## ` heading of any shape, or
/// end of file, with trailing blank lines trimmed.
fn changelog_section(changelog: &str, tag: &str) -> Option<String> {
    let mut lines = changelog.lines();
    for line in lines.by_ref() {
        let Some(rest) = line.strip_prefix("## ") else {
            continue;
        };
        let Some((version, _date)) = rest.split_once(" — ") else {
            continue;
        };
        if version != tag {
            continue;
        }
        let mut section = String::new();
        for line in lines.by_ref() {
            if line.starts_with("## ") {
                break;
            }
            section.push_str(line);
            section.push('\n');
        }
        return Some(section.trim().to_owned());
    }
    None
}

fn platform_paragraph(dist_dir: &Path) -> Result<String> {
    let mut targets = build_info_targets(dist_dir)?;
    targets.sort();
    targets.dedup();
    if targets.is_empty() {
        return Err(Error::new(format!(
            "{}: no *.build-info.txt files found -- nothing to describe as published",
            dist_dir.display()
        )));
    }
    let mut by_os: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for target in &targets {
        let (os, arch) = classify_target(target)?;
        verify_artifact_present(dist_dir, target, os)?;
        let architectures = by_os.entry(os).or_default();
        if !architectures.contains(&arch) {
            architectures.push(arch);
        }
    }
    let summary = if let [(os, architectures)] = by_os.iter().collect::<Vec<_>>().as_slice() {
        format!("{os} only ({})", join_architectures(architectures))
    } else {
        by_os
            .iter()
            .map(|(os, architectures)| format!("{os} ({})", join_architectures(architectures)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let macos_note = if by_os.contains_key("macOS") {
        "\n\n**macOS binaries are unsigned.** Gatekeeper will warn on first run — right-click (or \
         Control-click) the binary and choose Open, or clear the quarantine attribute directly with \
         `xattr -d com.apple.quarantine <path>`. Notarization needs an Apple Developer identity and \
         is a stated gap for a future increment, not an oversight."
    } else {
        ""
    };
    let second_builds = second_build_records(dist_dir)?;
    let reproduce = reproduce_paragraph(
        by_os.get("Linux").map_or(&[][..], Vec::as_slice),
        &second_builds,
        by_os.keys().any(|os| *os != "Linux"),
    );
    Ok(format!(
        "## Prebuilt binaries\n\
         \n\
         {summary}. Each archive contains the `prikk` binary, `LICENSE`, `THIRD-PARTY-NOTICES` (the licences of the crates linked into the binary), and a sibling `.sha256`\n\
         checksum plus `.build-info.txt` recording the exact toolchain and command used to build\n\
         it.{reproduce}\n\
         \n\
         `cargo install prikk --locked` remains the toolchain-based install path; these binaries are an\n\
         additional option, not a replacement.{macos_note}"
    ))
}

/// What the release job itself did for one Linux target (0.60.0 RB): `scripts/second_build_check.py` rebuilt the binary at a second checkout path **on the
/// same runner image** and appended `second-build: equal ...` to the target's `.build-info.txt` **only if the two SHA-256 values were equal** (otherwise it
/// fails the job and nothing is published). Read here from `dist/`, never assumed: the page claims a rebuild for exactly the targets whose build-info
/// records one. The value is the runner image the build-info names (`runner-image:`), so the page can say *which* image the equality is about.
fn second_build_records(dist_dir: &Path) -> Result<BTreeMap<String, String>> {
    let read_dir = std::fs::read_dir(dist_dir)
        .map_err(|error| Error::new(format!("{}: {error}", dist_dir.display())))?;
    let mut records = BTreeMap::new();
    for entry in read_dir {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .ends_with(".build-info.txt")
        {
            continue;
        }
        let contents = std::fs::read_to_string(entry.path())?;
        let Some(target) = contents
            .lines()
            .find_map(|line| line.strip_prefix("target: "))
        else {
            continue;
        };
        if !contents
            .lines()
            .any(|line| line.starts_with("second-build: equal "))
        {
            continue;
        }
        let image = contents
            .lines()
            .find_map(|line| line.strip_prefix("runner-image: "))
            .map(str::trim)
            .filter(|image| !image.is_empty())
            .map_or_else(
                || "(the build-info does not name it)".to_owned(),
                str::to_owned,
            );
        records.insert(target.to_owned(), image);
    }
    Ok(records)
}

/// What a reader can reproduce, said exactly (0.59.0 RH1, RH2; 0.60.0 RB). **A Linux binary is built with `scripts/reproducible_rustflags.py`'s `RUSTFLAGS`**,
/// which remap the three absolute paths a build embeds (the registry, the toolchain's source, the checkout). **The bytes also depend on the system's C
/// toolchain** (the C runtime objects the linker adds), which 0.59.0's page did not say and which made its claim for `x86_64` false for a rebuild on another
/// system. So the page says **what the release job did** -- rebuilt at a second checkout path on the same runner image, equal -- for the targets whose
/// `.build-info.txt` records it, and says **nothing is claimed for any other C toolchain**. A target whose build-info records no rebuild gets no equality
/// claim at all. The macOS and Windows binaries are built with the plain command and embed the runner's paths, so the sentence says that a rebuild gives
/// the same source and toolchain, not the same bytes. `.sha256` is the checksum of the *archive*, whose own bytes carry file times, so the comparison is
/// of the `prikk` file inside it.
/// **The labels the page's sentence names are the labels the workflow writes** (0.61.0 Series 1 part 6): see [`BUILD_INFO_LABELS`] and the test that holds the
/// two together.
fn reproduce_paragraph(
    linux_architectures: &[String],
    second_builds: &BTreeMap<String, String>,
    other: bool,
) -> String {
    let mut out = String::new();
    if !linux_architectures.is_empty() {
        out.push_str(
            "\n\
             \n\
             **Reproducing a Linux binary.** `.sha256` is the checksum of the archive, whose own bytes carry file times, so compare the `prikk` file inside it. \
             With the `rustc` that `.build-info.txt` names, in a POSIX shell, at the root of a checkout of the tag (`<triple>` is the archive's target):\n\
             \n\
             ```sh\n\
             git checkout <tag> && RUSTFLAGS=\"$(python3 scripts/reproducible_rustflags.py)\" cargo build -p prikk --release --target <triple> --locked\n\
             tar -xzOf prikk-<triple>.tar.gz prikk | sha256sum\n\
             sha256sum target/<triple>/release/prikk\n\
             ```\n\
             \n\
             The flags remap the three absolute paths a build embeds (the registry under `CARGO_HOME`, the toolchain's source, the checkout) to fixed names, so the \
             hash does not depend on the directory the checkout is in, on `CARGO_HOME`, or on whether `rust-src` is installed. **It does depend on the `rustc`, on \
             those flags, and on the system's C toolchain** (the C runtime objects the linker adds). `.build-info.txt` records the `rustc`, the flags, the runner \
             image, the versions of the system's `cc` (`system-cc:`) and `ld` (`system-ld:`), and the binary's own `.comment` lines (`binary-comment:`, from \
             `readelf -p .comment prikk`). **The system's `ld` is not always the linker that linked the binary:** the `.comment` lines name the compiler and, \
             where one is named, the linker (rustc's bundled `rust-lld` appears as a `Linker:` line). A different `rustc`, or a different C toolchain, gives a \
             different binary.",
        );
        for architecture in linux_architectures {
            let target = format!("{architecture}-unknown-linux-gnu");
            match second_builds.get(&target) {
                Some(image) => out.push_str(&format!(
                    "\n\
                     \n\
                     **For `{target}`, the release job rebuilt the binary at a second checkout path on the same runner image (`{image}`), and the two SHA-256 values \
                     were equal** (`second-build:` in its `.build-info.txt`). **For any other C toolchain nothing is claimed:** compare the `cc`, `ld` and `.comment` \
                     lines first; with the same ones and the same `rustc`, a different hash is a defect worth reporting."
                )),
                None => out.push_str(&format!(
                    "\n\
                     \n\
                     **`{target}` is built with the same flags, but its `.build-info.txt` records no rebuild at a second checkout path**, so nothing is claimed about \
                     the hash of a rebuild. Run the same commands with `<triple>` set to `{target}`; a difference on the same `rustc` and the same C toolchain is a \
                     defect worth reporting."
                )),
            }
        }
    }
    if other {
        out.push_str(
            "\n\
             \n\
             **The macOS and Windows binaries** are built with `cargo build -p prikk --release --target <triple> --locked` at the runner's own directories and embed \
             them. The same source and toolchain rebuild the same program, but not the same bytes, so a hash will not match.",
        );
    }
    out
}

/// Every target this function is asked about came from a `.build-info.txt` file that already
/// exists in `dist_dir` (`build_info_targets`'s job); this checks the archive and checksum that
/// same target's build-info claims to describe are *also* actually there, so notes never describe
/// an artifact that was never attached to the release (`RFC-107-stage-2-report-ruling-v1.md` §5).
fn verify_artifact_present(dist_dir: &Path, target: &str, os: &str) -> Result<()> {
    let extension = if os == "Windows" { "zip" } else { "tar.gz" };
    let archive = format!("prikk-{target}.{extension}");
    let checksum = format!("{archive}.sha256");
    for name in [&archive, &checksum] {
        if !dist_dir.join(name).is_file() {
            return Err(Error::new(format!(
                "{}: {name} is missing -- {target}'s build-info.txt exists but its archive is not \
                 attached; these notes would describe an artifact that was never published",
                dist_dir.display()
            )));
        }
    }
    Ok(())
}

fn join_architectures(architectures: &[String]) -> String {
    architectures
        .iter()
        .map(|architecture| format!("`{architecture}`"))
        .collect::<Vec<_>>()
        .join("/")
}

fn build_info_targets(dist_dir: &Path) -> Result<Vec<String>> {
    let read_dir = std::fs::read_dir(dist_dir)
        .map_err(|error| Error::new(format!("{}: {error}", dist_dir.display())))?;
    let mut targets = Vec::new();
    for entry in read_dir {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.ends_with(".build-info.txt") {
            continue;
        }
        let contents = std::fs::read_to_string(entry.path())?;
        let target = contents
            .lines()
            .find_map(|line| line.strip_prefix("target: "))
            .ok_or_else(|| Error::new(format!("{}: no `target:` line", entry.path().display())))?;
        targets.push(target.to_owned());
    }
    Ok(targets)
}

/// Every target triple prikk builds for is `ARCH-VENDOR-OS[-ABI]`; classifying by the vendor/OS
/// segment rather than an exact-triple lookup table means a new ABI variant of an already-supported
/// OS (an msvc/gnu Windows switch, for instance) still classifies correctly without this function
/// changing. An unrecognized triple fails closed rather than being silently mislabeled or dropped.
fn classify_target(target: &str) -> Result<(&'static str, String)> {
    let os = if target.contains("-unknown-linux-") {
        "Linux"
    } else if target.contains("-apple-darwin") {
        "macOS"
    } else if target.contains("-pc-windows-") {
        "Windows"
    } else {
        return Err(Error::new(format!("{target}: unrecognized target triple")));
    };
    let architecture = target
        .split('-')
        .next()
        .filter(|segment| !segment.is_empty())
        .ok_or_else(|| Error::new(format!("{target}: empty target triple")))?
        .to_owned();
    Ok((os, architecture))
}

#[cfg(test)]
#[path = "release_notes/tests.rs"]
mod tests;

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::{assemble, changelog_section, classify_target, platform_paragraph};

const SAMPLE_CHANGELOG: &str = "\
# Changelog

## 0.22.1 — 2026-08-18

**Fixed a bug.** Details here.

### Fixed

- one thing


## 0.22.0 — 2026-08-17

**Windows catches up.** More text.

## 0.1.0 PR-030

Legacy heading, no em dash, no date.

## Earlier PRs

Legacy heading with no version at all.
";

#[test]
fn extracts_the_exact_matching_version_section() {
    let section = changelog_section(SAMPLE_CHANGELOG, "0.22.0").expect("section must be found");
    assert_eq!(section, "**Windows catches up.** More text.");
}

#[test]
fn stops_at_the_next_heading_and_trims_trailing_blank_lines() {
    let section = changelog_section(SAMPLE_CHANGELOG, "0.22.1").expect("section must be found");
    assert_eq!(
        section,
        "**Fixed a bug.** Details here.\n\n### Fixed\n\n- one thing"
    );
}

#[test]
fn does_not_match_a_legacy_heading_with_no_em_dash() {
    assert!(changelog_section(SAMPLE_CHANGELOG, "0.1.0").is_none());
}

#[test]
fn does_not_prefix_match_a_longer_version() {
    // "0.22" must not match the "0.22.0" or "0.22.1" headings.
    assert!(changelog_section(SAMPLE_CHANGELOG, "0.22").is_none());
}

#[test]
fn returns_none_for_a_tag_with_no_entry() {
    assert!(changelog_section(SAMPLE_CHANGELOG, "9.9.9").is_none());
}

/// Writes a `.build-info.txt` for `target` plus the archive and checksum
/// `verify_artifact_present` requires beside it -- `.zip` for a Windows triple, `.tar.gz`
/// otherwise, matching `release.yml`'s own per-OS packaging shape.
fn write_target(dir: &Path, target: &str) {
    std::fs::write(
        dir.join(format!("prikk-{target}.build-info.txt")),
        format!("target: {target}\ncommit: deadbeef\ntag: 0.22.1\nbuild: cargo build\n"),
    )
    .unwrap();
    let extension = if target.contains("-pc-windows-") {
        "zip"
    } else {
        "tar.gz"
    };
    let archive = dir.join(format!("prikk-{target}.{extension}"));
    std::fs::write(&archive, b"synthetic archive contents").unwrap();
    std::fs::write(
        format!("{}.sha256", archive.display()),
        b"deadbeef  archive\n",
    )
    .unwrap();
}

/// Writes only the `.build-info.txt`, deliberately omitting the archive and checksum --
/// reproduces the RFC 107 Stage 2 defect (`RFC-107-stage-2-report-ruling-v1.md` §5): a target
/// described as published without ever having been attached to the release.
fn write_build_info_only(dir: &Path, name: &str, target: &str) {
    std::fs::write(
        dir.join(format!("prikk-{name}.build-info.txt")),
        format!("target: {target}\ncommit: deadbeef\ntag: 0.22.1\nbuild: cargo build\n"),
    )
    .unwrap();
}

#[test]
fn a_single_os_renders_as_only() {
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "x86_64-unknown-linux-gnu");
    write_target(temporary.path(), "aarch64-unknown-linux-gnu");
    let paragraph = platform_paragraph(temporary.path()).unwrap();
    // Architectures within an OS group are ordered by sorting the full target triple, not
    // hand-picked -- "aarch64-..." sorts before "x86_64-..." alphabetically.
    assert!(
        paragraph.starts_with("## Prebuilt binaries\n\nLinux only (`aarch64`/`x86_64`)."),
        "{paragraph}"
    );
    assert!(!paragraph.contains("unsigned"), "{paragraph}");
}

#[test]
fn multiple_operating_systems_are_listed_without_only() {
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "x86_64-unknown-linux-gnu");
    write_target(temporary.path(), "aarch64-apple-darwin");
    write_target(temporary.path(), "x86_64-pc-windows-msvc");
    let paragraph = platform_paragraph(temporary.path()).unwrap();
    assert!(
        paragraph.starts_with(
            "## Prebuilt binaries\n\nLinux (`x86_64`), Windows (`x86_64`), macOS (`aarch64`)."
        ),
        "{paragraph}"
    );
}

#[test]
fn a_macos_target_adds_the_unsigned_note() {
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "aarch64-apple-darwin");
    let paragraph = platform_paragraph(temporary.path()).unwrap();
    assert!(
        paragraph.contains("macOS binaries are unsigned"),
        "{paragraph}"
    );
    assert!(
        paragraph.contains("xattr -d com.apple.quarantine"),
        "{paragraph}"
    );
}

#[test]
fn a_windows_only_matrix_does_not_add_the_macos_note() {
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "x86_64-pc-windows-msvc");
    let paragraph = platform_paragraph(temporary.path()).unwrap();
    assert!(!paragraph.contains("unsigned"), "{paragraph}");
}

#[test]
fn an_unrecognized_triple_fails_closed() {
    let temporary = tempfile::tempdir().unwrap();
    // classify_target only looks at the vendor/OS segment, so an unfamiliar architecture on a
    // recognized OS (Linux) is not a good probe here -- it is deliberately accepted. What must
    // fail closed is an OS this project does not support at all.
    write_build_info_only(temporary.path(), "freebsd", "x86_64-unknown-freebsd");
    assert!(platform_paragraph(temporary.path()).is_err());
}

#[test]
fn no_build_info_files_fails_rather_than_publishing_nothing() {
    let temporary = tempfile::tempdir().unwrap();
    assert!(platform_paragraph(temporary.path()).is_err());
}

/// The completeness check RFC 107 Stage 2 added: a `.build-info.txt` with no matching archive
/// must fail rather than silently describe an unpublished artifact as published.
#[test]
fn a_build_info_file_with_no_matching_archive_fails_closed() {
    let temporary = tempfile::tempdir().unwrap();
    write_build_info_only(temporary.path(), "x86_64", "x86_64-unknown-linux-gnu");
    let error = platform_paragraph(temporary.path()).expect_err("archive is missing");
    assert!(
        error
            .to_string()
            .contains("prikk-x86_64-unknown-linux-gnu.tar.gz"),
        "{error}"
    );
}

/// Same defect, the shape it would actually take before RFC 107 Stage 2 §5's glob fix: the
/// archive present but not its checksum (or vice versa) must also fail, not just total absence.
#[test]
fn a_build_info_file_with_an_archive_but_no_checksum_fails_closed() {
    let temporary = tempfile::tempdir().unwrap();
    write_build_info_only(temporary.path(), "x86_64", "x86_64-pc-windows-msvc");
    std::fs::write(
        temporary.path().join("prikk-x86_64-pc-windows-msvc.zip"),
        b"synthetic",
    )
    .unwrap();
    let error = platform_paragraph(temporary.path()).expect_err("checksum is missing");
    assert!(
        error
            .to_string()
            .contains("prikk-x86_64-pc-windows-msvc.zip.sha256"),
        "{error}"
    );
}

#[test]
fn classify_target_recognizes_all_three_supported_platforms() {
    assert_eq!(
        classify_target("x86_64-unknown-linux-gnu").unwrap(),
        ("Linux", "x86_64".to_owned())
    );
    assert_eq!(
        classify_target("aarch64-apple-darwin").unwrap(),
        ("macOS", "aarch64".to_owned())
    );
    assert_eq!(
        classify_target("x86_64-pc-windows-gnu").unwrap(),
        ("Windows", "x86_64".to_owned())
    );
}

#[test]
fn assemble_fails_the_release_when_the_tag_has_no_changelog_entry() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::write(temporary.path().join("CHANGELOG.md"), SAMPLE_CHANGELOG).unwrap();
    let dist = temporary.path().join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    write_target(&dist, "x86_64-unknown-linux-gnu");

    let error = assemble(temporary.path(), "9.9.9", &dist).expect_err("no matching entry");
    assert!(error.to_string().contains("9.9.9"), "{error}");
}

#[test]
fn assemble_joins_the_changelog_section_platforms_and_release_authority() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::write(temporary.path().join("CHANGELOG.md"), SAMPLE_CHANGELOG).unwrap();
    let dist = temporary.path().join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    write_target(&dist, "x86_64-unknown-linux-gnu");

    let notes = assemble(temporary.path(), "0.22.0", &dist).unwrap();
    assert!(
        notes.starts_with("**Windows catches up.** More text."),
        "{notes}"
    );
    assert!(notes.contains("## Prebuilt binaries"), "{notes}");
    assert!(notes.contains("Linux only (`x86_64`)."), "{notes}");
    assert!(!notes.contains("mutation"), "{notes}");
    assert!(
        notes.contains("## Release authority — read before relying on this release"),
        "{notes}"
    );
    // RFC 152 §4: the paragraph states how prikk releases -- one maintainer key, transport integrity,
    // no second signer or support window -- and no longer the retired DC-35 audit.
    assert!(
        notes.contains("signed by the project's one maintainer key"),
        "{notes}"
    );
    assert!(
        notes.contains("no second signer, no\nsupport window"),
        "{notes}"
    );
    assert!(!notes.contains("DC-35"), "{notes}");
    assert!(!notes.contains("fail-closed"), "{notes}");
}

/// The newest release `CHANGELOG.md` holds today: the first `## X.Y.Z — DATE` heading. **Not a fixed tag** (0.70.0): `CHANGELOG.md` holds only the
/// current block of ten releases, so a tag named here would stop being found at the cut that opens the next block, when the finished block moves to
/// `changelog/`. The newest one is always there.
fn newest_release_in_the_changelog(root: &Path) -> String {
    let changelog =
        std::fs::read_to_string(root.join("CHANGELOG.md")).expect("CHANGELOG.md is readable");
    changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .filter_map(|rest| rest.split_once(" — "))
        .map(|(version, _date)| version)
        .find(|version| version.split('.').count() == 3)
        .expect("CHANGELOG.md holds a release heading")
        .to_string()
}

/// Runs the real assembly against the live repository's own `CHANGELOG.md` for the most recent
/// released tag, against a synthetic `dist/` shaped like today's actual two-target Linux matrix --
/// proof the derivation works end to end against real content, not only synthetic fixtures.
#[test]
fn real_changelog_produces_notes_for_the_current_release() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root");
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "x86_64-unknown-linux-gnu");
    write_target(temporary.path(), "aarch64-unknown-linux-gnu");

    let tag = newest_release_in_the_changelog(root);
    let notes =
        assemble(root, &tag, temporary.path()).expect("the newest release has a changelog entry");
    assert!(notes.contains("## Prebuilt binaries"), "{notes}");
    assert!(
        notes.contains("Linux only (`aarch64`/`x86_64`)."),
        "{notes}"
    );
    assert!(notes.contains("## Release authority"), "{notes}");
}

/// Same real-`CHANGELOG.md` proof as above, but shaped like Stage 2's actual four-target matrix
/// (two Linux, one macOS, one Windows) -- confirms the completeness check and the macOS note both
/// work against the live changelog content, not only synthetic fixtures.
#[test]
fn real_changelog_produces_notes_for_the_stage_2_matrix() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root");
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "x86_64-unknown-linux-gnu");
    write_target(temporary.path(), "aarch64-unknown-linux-gnu");
    write_target(temporary.path(), "aarch64-apple-darwin");
    write_target(temporary.path(), "x86_64-pc-windows-msvc");

    let tag = newest_release_in_the_changelog(root);
    let notes =
        assemble(root, &tag, temporary.path()).expect("the newest release has a changelog entry");
    assert!(
        notes.contains("Linux (`aarch64`/`x86_64`), Windows (`x86_64`), macOS (`aarch64`)."),
        "{notes}"
    );
    assert!(notes.contains("macOS binaries are unsigned"), "{notes}");
}

/// RFC 169 §5 item 3: every release's notes end with the fingerprint line, naming the fingerprint and `git tag -v <tag>`.
#[test]
fn the_notes_end_with_the_fingerprint_line_for_the_tag() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::write(temporary.path().join("CHANGELOG.md"), SAMPLE_CHANGELOG).unwrap();
    let dist = temporary.path().join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    write_target(&dist, "x86_64-unknown-linux-gnu");
    let notes = assemble(temporary.path(), "0.22.0", &dist).unwrap();
    let last = notes.trim_end().lines().last().unwrap();
    assert_eq!(last, super::fingerprint_line("0.22.0"));
    assert!(last.contains(super::RELEASE_KEY_FINGERPRINT), "{last}");
    assert!(
        last.contains("`git verify-tag --raw 0.22.0 2>&1 | grep VALIDSIG`"),
        "{last}"
    );
}

/// RFC 169 §5 item 3 and Addendum 1: the fingerprint constant, `SECURITY.md` and `install.md` agree, or this test fails.
/// Control: change one hex digit of the constant and this goes red.
#[test]
fn the_fingerprint_agrees_with_the_docs() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in ["SECURITY.md", "docs/src/guide/install.md"] {
        let text = std::fs::read_to_string(repo.join(file)).unwrap();
        assert!(
            text.contains(super::RELEASE_KEY_FINGERPRINT),
            "{file} must state the release key fingerprint {}",
            super::RELEASE_KEY_FINGERPRINT
        );
    }
}

/// 0.59.0 RH1: the reproduce sentence is exact for what it covers. A Linux target gets the command with the path-remapping `RUSTFLAGS` and the
/// comparison of the binary inside the archive (not of the archive, whose bytes carry file times); a macOS or Windows target gets the plain
/// statement that a rebuild is not the same bytes; neither gets the other's sentence.
#[test]
fn the_reproduce_sentence_says_exactly_what_matches() {
    let linux_only = {
        let temporary = tempfile::tempdir().unwrap();
        write_target(temporary.path(), "x86_64-unknown-linux-gnu");
        platform_paragraph(temporary.path()).unwrap()
    };
    assert!(
        linux_only.contains("**Reproducing a Linux binary.**"),
        "{linux_only}"
    );
    assert!(
        linux_only.contains(
            "RUSTFLAGS=\"$(python3 scripts/reproducible_rustflags.py)\" cargo build -p prikk --release --target <triple> --locked"
        ),
        "{linux_only}"
    );
    assert!(
        linux_only.contains("tar -xzOf prikk-<triple>.tar.gz prikk | sha256sum"),
        "{linux_only}"
    );
    assert!(
        linux_only.contains("sha256sum target/<triple>/release/prikk"),
        "{linux_only}"
    );
    assert!(
        !linux_only.contains("macOS and Windows binaries"),
        "{linux_only}"
    );
    assert!(!linux_only.contains("reproduce with:"), "{linux_only}");

    let macos_only = {
        let temporary = tempfile::tempdir().unwrap();
        write_target(temporary.path(), "aarch64-apple-darwin");
        platform_paragraph(temporary.path()).unwrap()
    };
    assert!(
        macos_only.contains("**The macOS and Windows binaries**"),
        "{macos_only}"
    );
    assert!(macos_only.contains("not the same bytes"), "{macos_only}");
    assert!(
        !macos_only.contains("reproducible_rustflags"),
        "{macos_only}"
    );

    let mixed = {
        let temporary = tempfile::tempdir().unwrap();
        write_target(temporary.path(), "x86_64-unknown-linux-gnu");
        write_target(temporary.path(), "x86_64-pc-windows-msvc");
        platform_paragraph(temporary.path()).unwrap()
    };
    assert!(mixed.contains("**Reproducing a Linux binary.**"), "{mixed}");
    assert!(
        mixed.contains("**The macOS and Windows binaries**"),
        "{mixed}"
    );
}

/// Writes `target`'s build-info the way the release job leaves it once `scripts/second_build_check.py` has passed: the runner image, and the
/// `second-build: equal` line that script appends only when the two SHA-256 values were equal.
fn write_target_with_second_build(dir: &Path, target: &str, image: &str) {
    write_target(dir, target);
    let path = dir.join(format!("prikk-{target}.build-info.txt"));
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&format!("runner-image: {image}\n"));
    text.push_str("second-build: equal sha256=00ff (rebuilt at a second checkout path on this runner image)\n");
    std::fs::write(path, text).unwrap();
}

/// 0.60.0 RB: **the page says what the release job measured, and nothing wider.** For a Linux target whose `.build-info.txt` records the second build, the
/// page says the release job rebuilt it at a second checkout path **on that runner image** and the two SHA-256 values were equal, and says that for any
/// other C toolchain nothing is claimed. For a target whose build-info records none, it makes no equality claim. **The 0.59.0 sentence ("the two SHA-256 values
/// are equal", which was measured between local rebuilds and false for a rebuild on another C toolchain) is on no page.** Every Linux page names the C
/// toolchain as an input of the bytes.
/// **Perturb (1):** put the old sentence back in the recorded arm: the old-sentence assertion goes red. **Perturb (2):** make the recorded arm
/// unconditional (ignore the build-info): the `aarch64` page, which records nothing, goes red.
#[test]
fn the_page_claims_a_rebuild_only_for_a_target_whose_build_info_records_one() {
    const OLD: &str = "the two SHA-256 values are equal";
    const IMAGE: &str = "ubuntu26 20261122.9.1";
    let page = |recorded: &[&str], unrecorded: &[&str]| {
        let temporary = tempfile::tempdir().unwrap();
        for target in recorded {
            write_target_with_second_build(temporary.path(), target, IMAGE);
        }
        for target in unrecorded {
            write_target(temporary.path(), target);
        }
        platform_paragraph(temporary.path()).unwrap()
    };

    let x86 = page(&["x86_64-unknown-linux-gnu"], &[]);
    assert!(
        x86.contains(
            "**For `x86_64-unknown-linux-gnu`, the release job rebuilt the binary at a second checkout path on the same runner image (`ubuntu26 20261122.9.1`), and the two SHA-256 values were equal**"
        ),
        "{x86}"
    );
    assert!(
        x86.contains("**For any other C toolchain nothing is claimed:**"),
        "{x86}"
    );
    assert!(!x86.contains("records no rebuild"), "{x86}");

    let arm = page(&[], &["aarch64-unknown-linux-gnu"]);
    assert!(
        arm.contains(
            "**`aarch64-unknown-linux-gnu` is built with the same flags, but its `.build-info.txt` records no rebuild at a second checkout path**"
        ),
        "{arm}"
    );
    assert!(!arm.contains("were equal"), "{arm}");
    assert!(!arm.contains("nothing is claimed:**"), "{arm}");
    // The command is still given: it is how a reader checks.
    assert!(
        arm.contains("RUSTFLAGS=\"$(python3 scripts/reproducible_rustflags.py)\""),
        "{arm}"
    );

    let both = page(
        &["x86_64-unknown-linux-gnu"],
        &["aarch64-unknown-linux-gnu"],
    );
    assert_eq!(both.matches("were equal").count(), 1, "{both}");
    assert!(
        both.contains("records no rebuild at a second checkout path"),
        "{both}"
    );

    // A runner that exports no image variables leaves `runner-image:` blank: the page says the build-info does not name it, never an empty name.
    let blank = {
        let temporary = tempfile::tempdir().unwrap();
        write_target_with_second_build(temporary.path(), "x86_64-unknown-linux-gnu", "  ");
        platform_paragraph(temporary.path()).unwrap()
    };
    assert!(
        blank.contains("same runner image (`(the build-info does not name it)`)"),
        "{blank}"
    );

    for rendered in [&x86, &arm, &both] {
        assert!(
            !rendered.contains(OLD),
            "the 0.59.0 sentence is back: {rendered}"
        );
        assert!(
            rendered.contains("and on the system's C toolchain**"),
            "{rendered}"
        );
        assert!(
            !rendered.contains("`cc` and `ld` that linked the binary"),
            "the 0.60.0 sentence (the system's `ld` linked it) is back: {rendered}"
        );
    }
}

/// 0.61.0 Series 1 part 6 (external 063 section 1): **the page says what `.build-info.txt` records, and the workflow records exactly that.** The `x86_64` asset of 0.60.0
/// was linked by rustc's bundled `rust-lld` while its build-info recorded the runner's GNU `ld`, and the page said the recorded `ld` *linked the binary*. Now each
/// Linux packaging step writes `system-cc:`, `system-ld:` and `binary-comment:` (the output of `readelf -p .comment` of the file it ships), and the sentence names
/// those three, in backticks, and says the system's `ld` is not always the linker that linked the binary. **Both directions:** every label in `BUILD_INFO_LABELS`
/// is written by each Linux step and named by the page; and a `system-` or `binary-` label the workflow writes that is not in the list fails (a line added to
/// the workflow without the sentence).
/// **Perturb (1):** remove the `binary-comment:` echo from one Linux step: the first assertion fails naming the step. **Perturb (2):** add `echo "system-as:"` to a
/// step: the unlisted-label assertion fails. **Perturb (3):** drop `(`binary-comment:`...)` from the sentence: the page assertion fails.
#[test]
fn the_page_names_the_build_info_lines_the_workflow_writes() {
    use super::BUILD_INFO_LABELS;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap();
    let workflow =
        std::fs::read_to_string(root.join(".github/workflows/release-build.yml")).unwrap();
    // The two Linux packaging steps.
    let steps: Vec<&str> = workflow
        .split("      - name: ")
        .filter(|step| step.starts_with("Package (") && step.contains("-unknown-linux-gnu)"))
        .collect();
    assert_eq!(steps.len(), 2, "two Linux packaging steps");
    for step in &steps {
        let name = step.lines().next().unwrap();
        for label in BUILD_INFO_LABELS {
            assert!(
                step.contains(&format!("echo \"{label}\" >> dist/")),
                "{name} does not write `{label}`"
            );
        }
        assert!(
            step.contains("readelf -p .comment stage/prikk >> dist/"),
            "{name} does not record the shipped binary's own `.comment` lines"
        );
        // No label of the same family the page does not name.
        for line in step.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("echo \"") {
                if let Some(label) = rest.split('"').next() {
                    if (label.starts_with("system-") || label.starts_with("binary-"))
                        && label.ends_with(':')
                    {
                        assert!(
                            BUILD_INFO_LABELS.contains(&label),
                            "{name} writes `{label}`, which the page does not name"
                        );
                    }
                }
            }
        }
    }
    let temporary = tempfile::tempdir().unwrap();
    write_target(temporary.path(), "x86_64-unknown-linux-gnu");
    let page = platform_paragraph(temporary.path()).unwrap();
    for label in BUILD_INFO_LABELS {
        assert!(
            page.contains(&format!("`{label}`")),
            "the page does not name `{label}`: {page}"
        );
    }
    assert!(page.contains("`readelf -p .comment prikk`"), "{page}");
    assert!(
        page.contains("is not always the linker that linked the binary"),
        "{page}"
    );
}

/// 0.59.0 RH1: `scripts/reproducible_rustflags.py`, the one thing the appendix's command and `release.yml` both run. Its output names the three
/// prefixes, each remapped to a fixed name; and it refuses a path RUSTFLAGS cannot carry rather than print flags that split in the wrong place.
#[cfg(unix)]
#[test]
fn the_flags_script_remaps_three_prefixes_and_refuses_a_path_with_a_space() {
    use std::process::Command;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap()
        .to_path_buf();
    let script = root.join("scripts/reproducible_rustflags.py");
    let run = |dir: &std::path::Path| {
        Command::new("python3")
            .arg(&script)
            .current_dir(dir)
            .output()
    };
    let Ok(output) = run(&root) else {
        return; // no python3 on this machine: nothing to measure
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let flags = String::from_utf8(output.stdout).unwrap();
    let parts: Vec<&str> = flags.split(' ').collect();
    let [registry, toolchain, checkout] = parts.as_slice() else {
        panic!("three flags expected: {flags}");
    };
    assert!(
        parts
            .iter()
            .all(|part| part.starts_with("--remap-path-prefix=")),
        "{flags}"
    );
    assert!(registry.ends_with("=/cargo"), "{flags}");
    let commit = toolchain
        .rsplit_once("=/rustc/")
        .map(|(_, commit)| commit)
        .unwrap_or("");
    assert!(
        commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit()),
        "{flags}"
    );
    assert!(toolchain.contains("/lib/rustlib/src/rust="), "{flags}");
    assert_eq!(
        *checkout,
        format!("--remap-path-prefix={}=/src", root.display()),
        "{flags}"
    );

    let spaced = tempfile::tempdir().unwrap().path().join("a b");
    std::fs::create_dir_all(&spaced).unwrap();
    let refused = run(&spaced).unwrap();
    assert!(!refused.status.success());
    assert!(
        refused.stdout.is_empty(),
        "no flags are printed for a path that cannot carry them"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("contains whitespace"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
}

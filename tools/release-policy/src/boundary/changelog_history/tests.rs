#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::process::Command;

use super::{Block, LEGACY_TAGS_WITHOUT_DATED_HEADINGS, changelog_headings, check, is_release_tag};
use crate::boundary::BoundaryError;

#[test]
fn is_release_tag_accepts_the_unprefixed_x_y_z_shape() {
    assert!(is_release_tag("0.23.0"));
    assert!(is_release_tag("12.0.100"));
}

#[test]
fn is_release_tag_rejects_anything_else() {
    assert!(!is_release_tag("v0.23.0"), "prefixed");
    assert!(!is_release_tag("0.23"), "two components");
    assert!(!is_release_tag("0.23.0.1"), "four components");
    assert!(!is_release_tag("0.23.0-rc1"), "non-numeric suffix");
    assert!(!is_release_tag(""), "empty");
    assert!(!is_release_tag("release"), "not a version at all");
}

const SAMPLE_CHANGELOG: &str = "\
# Changelog

## 0.2.0 — 2026-01-02

Second release.

## 0.1.0 — 2026-01-01

First release.
";

#[test]
fn changelog_headings_extracts_every_version_token_in_file_order() {
    assert_eq!(changelog_headings(SAMPLE_CHANGELOG), vec!["0.2.0", "0.1.0"]);
}

#[test]
fn changelog_headings_keeps_duplicates_rather_than_deduplicating() {
    let changelog = "## 0.1.0 — 2026-01-01\n\nfirst\n\n## 0.1.0 — 2026-01-02\n\nagain\n";
    assert_eq!(changelog_headings(changelog), vec!["0.1.0", "0.1.0"]);
}

/// A scratch git repository with one commit and whichever tags the caller names, so `check`'s own
/// `git tag --list` call has something real to read -- the same "scratch worktree" idea control 2
/// asks for, built as a reusable fixture rather than a one-off manual step.
fn scratch_repo(tags: &[&str]) -> tempfile::TempDir {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "--quiet"]);
    git(&["config", "user.email", "test@example.invalid"]);
    git(&["config", "user.name", "test"]);
    std::fs::write(root.join("CHANGELOG.md"), "# Changelog\n").unwrap();
    git(&["add", "CHANGELOG.md"]);
    // `-c commit.gpgsign=false`: same reason as the tag below -- a machine with
    // `commit.gpgsign = true` otherwise makes this fixture call gpg (RFC 136 increment 0 review).
    git(&[
        "-c",
        "commit.gpgsign=false",
        "commit",
        "--quiet",
        "-m",
        "genesis",
    ]);
    for tag in tags {
        // `-c tag.gpgsign=false` overrides a developer machine's own global
        // `tag.gpgsign = true` (which turns a plain `git tag <name>` into a signed tag that
        // requires a message and fails non-interactively with "fatal: no tag message?") -- this
        // fixture needs an ordinary lightweight tag regardless of the caller's global git config.
        git(&["-c", "tag.gpgsign=false", "tag", tag]);
    }
    temporary
}

#[test]
fn check_reports_no_tags_found_rather_than_passing_vacuously() {
    let temporary = scratch_repo(&[]);
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        format!("{errors:?}").contains("no release tags found"),
        "{errors:?}"
    );
}

#[test]
fn check_ignores_a_tag_that_is_not_a_release_version() {
    let temporary = scratch_repo(&["not-a-version"]);
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    // A non-version tag is filtered out entirely, leaving the tag set empty -- same as no tags at
    // all, not a false pass and not a spurious per-tag failure naming a tag this gate never
    // claims to cover.
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        format!("{errors:?}").contains("no release tags found"),
        "{errors:?}"
    );
}

#[test]
fn check_fails_on_the_real_defect_a_tag_with_no_matching_heading() {
    let temporary = scratch_repo(&["0.1.0", "0.2.0"]);
    // Only 0.2.0's heading is present -- 0.1.0's own was overwritten, the exact shape of the real
    // defect this gate exists to catch.
    std::fs::write(
        temporary.path().join("CHANGELOG.md"),
        "# Changelog\n\n## 0.2.0 — 2026-01-02\n\nSecond release.\n",
    )
    .unwrap();
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(detail.contains("0.1.0"), "{detail}");
    assert!(detail.contains("0 `## 0.1.0"), "{detail}");
}

#[test]
fn check_fails_on_a_duplicated_heading_too() {
    let temporary = scratch_repo(&["0.1.0"]);
    std::fs::write(
        temporary.path().join("CHANGELOG.md"),
        "# Changelog\n\n## 0.1.0 — 2026-01-01\n\nfirst\n\n## 0.1.0 — 2026-01-02\n\nagain\n",
    )
    .unwrap();
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(format!("{errors:?}").contains("2 `## 0.1.0"), "{errors:?}");
}

/// The provisional exemption (see its own doc comment) exists only for these two named tags --
/// this pins that the list stays exactly what the report describes, so a future edit that widens
/// it silently is itself a test failure, not a quiet scope creep.
#[test]
fn legacy_exemption_list_is_exactly_the_two_named_pre_convention_tags() {
    assert_eq!(LEGACY_TAGS_WITHOUT_DATED_HEADINGS, ["0.0.1", "0.1.1"]);
}

/// An exempted tag with no heading at all is not reported, even though it would fail
/// [`check_fails_on_the_real_defect_a_tag_with_no_matching_heading`]'s own assertion if it were
/// not exempt -- proof the exemption actually suppresses the failure, not just that it happens not
/// to trigger one in the real repository.
#[test]
fn check_does_not_report_a_tag_on_the_legacy_exemption_list() {
    let exempt_tag = LEGACY_TAGS_WITHOUT_DATED_HEADINGS
        .first()
        .expect("exemption list is non-empty");
    let temporary = scratch_repo(&["0.2.0", exempt_tag]);
    std::fs::write(
        temporary.path().join("CHANGELOG.md"),
        "# Changelog\n\n## 0.2.0 — 2026-01-02\n\nOnly the non-exempt tag has a heading.\n",
    )
    .unwrap();
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
}

/// The self-guard (RFC 127 §3.3): an exemption must stay true, or the gate must refuse and name
/// the stale entry, rather than keep silently skipping a tag that has since gained a conforming
/// heading. Shown red (heading present) then green (heading removed) -- the amendment's own
/// control 1.
#[test]
fn check_fails_when_a_legacy_exemption_gains_a_conforming_heading() {
    let exempt_tag = LEGACY_TAGS_WITHOUT_DATED_HEADINGS
        .first()
        .expect("exemption list is non-empty");
    let temporary = scratch_repo(&["0.2.0", exempt_tag]);

    // Red: the exempt tag now has a conforming heading -- its exemption is stale.
    std::fs::write(
        temporary.path().join("CHANGELOG.md"),
        format!(
            "# Changelog\n\n## 0.2.0 — 2026-01-02\n\nSecond release.\n\n\
             ## {exempt_tag} — 2026-01-01\n\nNow dated.\n"
        ),
    )
    .unwrap();
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(detail.contains(exempt_tag), "{detail}");
    assert!(detail.contains("stale"), "{detail}");

    // Green: heading removed again, self-guard clears.
    std::fs::write(
        temporary.path().join("CHANGELOG.md"),
        "# Changelog\n\n## 0.2.0 — 2026-01-02\n\nSecond release.\n",
    )
    .unwrap();
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn check_passes_when_every_tagged_version_has_exactly_one_heading() {
    let temporary = scratch_repo(&["0.1.0", "0.2.0"]);
    std::fs::write(temporary.path().join("CHANGELOG.md"), SAMPLE_CHANGELOG).unwrap();
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
}

// ---- 0.70.0: the changelog is `CHANGELOG.md` (the current block of ten) and `changelog/` (each finished block) ----

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn errors_of(temporary: &tempfile::TempDir) -> Vec<BoundaryError> {
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(temporary.path(), &mut errors).unwrap();
    errors
}

/// The current block, as the file is after the split: its preamble, `Unreleased`, the releases of one block of ten, and the list.
const CURRENT: &str = "# Changelog\n\n## Unreleased\n\n## 0.61.0 — 2026-12-02\n\nSecond.\n\n## 0.60.0 — 2026-11-30\n\nFirst.\n\n\
                       ## Earlier releases\n\n- [0.50 to 0.59](changelog/0.50-0.59.md)\n";
/// A finished block, as a file in `changelog/`.
const FINISHED: &str = "# Changelog: 0.50 to 0.59\n\nThese sections are what those releases published.\n\n## 0.59.0 — 2026-11-28\n\nx\n";

/// The split layout passes when every tag has exactly one heading, wherever it is (each rule's own tests below are red against it).
#[test]
fn check_passes_when_the_headings_are_split_across_changelog_and_the_history_files() {
    let temporary = scratch_repo(&["0.59.0", "0.60.0", "0.61.0", "0.1.0"]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(temporary.path(), "changelog/0.50-0.59.md", FINISHED);
    // The first block holds the pre-convention shapes, and the sections of the 0.0 to 0.9 releases.
    write(
        temporary.path(),
        "changelog/0.0-0.9.md",
        "# Changelog: 0.0 to 0.9\n\nMoved.\n\n## 0.1.0 — 2026-07-01\n\nx\n\n## 0.1.1 Housekeeping\n\ny\n\n## 0.1.0 PR-030\n\nz\n\n## Earlier PRs\n\nw\n",
    );
    let errors = errors_of(&temporary);
    assert!(errors.is_empty(), "{errors:?}");
}

/// The rule the split exists to keep: **a heading found twice across the files** is refused, and the error names the files.
#[test]
fn check_fails_on_a_heading_duplicated_across_changelog_and_a_history_file() {
    let temporary = scratch_repo(&["0.59.0", "0.60.0", "0.61.0"]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(temporary.path(), "changelog/0.50-0.59.md", FINISHED);
    write(
        temporary.path(),
        "changelog/0.60-0.69.md",
        "# x\n\n## 0.60.0 — 2026-11-30\n\nagain\n",
    );
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(detail.contains("2 `## 0.60.0"), "{detail}");
    assert!(
        detail.contains("CHANGELOG.md, changelog/0.60-0.69.md"),
        "the error names both files: {detail}"
    );
}

/// A released tag whose heading is in **no** file is refused, even though the other files are sound.
#[test]
fn check_fails_on_a_tag_whose_heading_is_in_no_file() {
    let temporary = scratch_repo(&["0.55.0", "0.59.0", "0.60.0", "0.61.0"]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(temporary.path(), "changelog/0.50-0.59.md", FINISHED);
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        format!("{errors:?}").contains("0.55.0: 0 `## 0.55.0"),
        "{errors:?}"
    );
}

/// **A section in the wrong file.** `## 0.45.0` in `0.50-0.59.md`: it is found once, so rule 1 is satisfied, and only the placement rule can refuse it.
#[test]
fn check_fails_on_a_section_in_the_wrong_file() {
    let temporary = scratch_repo(&["0.45.0", "0.59.0", "0.60.0", "0.61.0"]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(
        temporary.path(),
        "changelog/0.50-0.59.md",
        &format!("{FINISHED}\n## 0.45.0 — 2026-09-17\n\nmisplaced\n"),
    );
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(detail.contains("changelog/0.50-0.59.md"), "{detail}");
    assert!(detail.contains("## 0.45.0 — 2026-09-17"), "{detail}");
    assert!(detail.contains("wrong file"), "{detail}");
}

/// **Two blocks in `CHANGELOG.md`** (`## 0.70.0` beside 0.69.0, 0.6x not moved): the rule that makes "the release that opens a block moves the finished one" hold by itself.
#[test]
fn check_fails_on_two_blocks_in_the_changelog() {
    let temporary = scratch_repo(&["0.69.0", "0.70.0"]);
    write(
        temporary.path(),
        "CHANGELOG.md",
        "# Changelog\n\n## 0.70.0 — 2026-12-30\n\nnew\n\n## 0.69.0 — 2026-12-20\n\nold\n",
    );
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(detail.contains("more than one block of ten"), "{detail}");
    assert!(
        detail.contains("0.70 to 0.79") && detail.contains("0.60 to 0.69"),
        "{detail}"
    );
    assert!(
        detail.contains("changelog/0.60-0.69.md"),
        "the error names the file to move it to: {detail}"
    );
}

/// **A stray name in `changelog/`** is an error, and so is a directory there: a gate that reads a folder must not skip what it does not recognise.
#[test]
fn check_fails_on_a_stray_file_name_in_the_history_directory() {
    let temporary = scratch_repo(&["0.59.0", "0.60.0", "0.61.0"]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(temporary.path(), "changelog/0.50-0.59.md", FINISHED);
    write(temporary.path(), "changelog/notes.md", "# notes\n");
    write(temporary.path(), "changelog/0.5-0.14.md", "# not a block\n");
    std::fs::create_dir_all(temporary.path().join("changelog/0.60-0.69.md")).unwrap();
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 3, "{errors:?}");
    let detail = format!("{errors:?}");
    for name in [
        "changelog/notes.md",
        "changelog/0.5-0.14.md",
        "changelog/0.60-0.69.md",
    ] {
        assert!(detail.contains(name), "{name} is named: {detail}");
    }
}

/// **An exempt tag that gains a heading in a `changelog/` file** is refused (the self-guard reads every file, not only `CHANGELOG.md`).
#[test]
fn check_fails_when_an_exempt_tag_gains_a_heading_in_a_history_file() {
    let exempt_tag = LEGACY_TAGS_WITHOUT_DATED_HEADINGS
        .first()
        .expect("exemption list is non-empty");
    let temporary = scratch_repo(&["0.59.0", "0.60.0", "0.61.0", exempt_tag]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(temporary.path(), "changelog/0.50-0.59.md", FINISHED);
    write(
        temporary.path(),
        "changelog/0.0-0.9.md",
        &format!(
            "# Changelog: 0.0 to 0.9\n\nMoved.\n\n## {exempt_tag} — 2026-07-01\n\nnow dated\n"
        ),
    );
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(
        detail.contains("stale") && detail.contains(exempt_tag),
        "{detail}"
    );
    assert!(
        detail.contains("changelog/0.0-0.9.md"),
        "the error names the file: {detail}"
    );
}

/// A heading of another shape (`## Earlier PRs`) belongs to the first block's file only: red in `0.50-0.59.md`, green in `0.0-0.9.md`.
#[test]
fn check_allows_a_non_release_heading_only_in_the_first_blocks_file() {
    let temporary = scratch_repo(&["0.59.0", "0.60.0", "0.61.0"]);
    write(temporary.path(), "CHANGELOG.md", CURRENT);
    write(
        temporary.path(),
        "changelog/0.50-0.59.md",
        &format!("{FINISHED}\n## Earlier PRs\n\nnot here\n"),
    );
    let errors = errors_of(&temporary);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let detail = format!("{errors:?}");
    assert!(
        detail.contains("## Earlier PRs") && detail.contains("not a release heading"),
        "{detail}"
    );

    write(temporary.path(), "changelog/0.50-0.59.md", FINISHED);
    write(
        temporary.path(),
        "changelog/0.0-0.9.md",
        "# Changelog: 0.0 to 0.9\n\nMoved.\n\n## Earlier PRs\n\nhere\n",
    );
    let errors = errors_of(&temporary);
    assert!(errors.is_empty(), "{errors:?}");
}

/// A block's file name is spelled exactly one way, so two names cannot mean one block.
#[test]
fn a_block_is_named_0_n0_to_0_n9() {
    for name in ["0.0-0.9.md", "0.10-0.19.md", "0.60-0.69.md", "1.0-1.9.md"] {
        assert!(Block::from_file_name(name).is_some(), "{name}");
    }
    for name in [
        "0.5-0.14.md",
        "0.10-0.20.md",
        "0.10-0.19.txt",
        "0.10-0.19.md.bak",
        "00.10-00.19.md",
        "0.010-0.019.md",
        "0.10-1.19.md",
        "notes.md",
        "",
    ] {
        assert!(Block::from_file_name(name).is_none(), "{name:?}");
    }
    assert_eq!(
        Block::from_file_name("0.60-0.69.md").unwrap().file_name(),
        "0.60-0.69.md"
    );
}

/// Control 1/2's own evidence, automated: the real repository's own tags, checked against its own
/// real, now-restored `CHANGELOG.md` — proof the gate passes against real content post-fix, not
/// only synthetic fixtures. If a future release ever reintroduces the RFC 127 defect, this is the
/// test that goes red.
#[test]
fn check_passes_against_the_real_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root");
    let mut errors: Vec<BoundaryError> = Vec::new();
    check(root, &mut errors).expect("git must be available and CHANGELOG.md must be readable");
    // A checkout with no tags (a shallow CI clone before this increment's own `fetch-tags: true`
    // fix) reads as the "no release tags found" case -- not a failure of this test, since it is
    // exactly the ambiguity RFC 127 §3's "fail loudly, not vacuously" rule is about. Skip rather
    // than assert cleanliness when this local clone genuinely has none, and say so.
    if errors.len() == 1 && format!("{errors:?}").contains("no release tags found") {
        eprintln!(
            "skipping: this checkout has no tags (run `git fetch --tags` to exercise the real \
             check)"
        );
        return;
    }
    assert!(errors.is_empty(), "{errors:?}");
}

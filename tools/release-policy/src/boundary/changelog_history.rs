//! RFC 127: every released tag keeps exactly one matching `## X.Y.Z — DATE` heading in the
//! changelog, checked in the standing gate set rather than only at release time.
//!
//! **The changelog is `CHANGELOG.md` and `changelog/` (0.70.0).** `CHANGELOG.md` holds the current block of ten
//! releases (today 0.70 to 0.79); each finished block is one file, `changelog/0.N0-0.N9.md` (`0.0-0.9.md` for the first), its
//! sections moved there unchanged by the release that opens the next block. This gate reads **all of them**:
//!
//! 1. every released tag has **exactly one** `## X.Y.Z — DATE` heading across the files, and an exempt tag has none (an error
//!    names the files a heading is in);
//! 2. a heading `## 0.M.P` in `changelog/0.N0-0.N9.md` has `N0 <= M <= N9`, and a heading of any other shape (`## 0.1.0 PR-030`,
//!    `## Earlier PRs`) is in `changelog/0.0-0.9.md` and nowhere else in `changelog/`;
//! 3. `CHANGELOG.md` holds **one** block: its release headings all belong to the newest block among them, which is what makes the
//!    rule "the release that opens a block moves the finished one" hold by itself (writing `## 0.70.0` with 0.6x still there fails);
//! 4. a file in `changelog/` whose name is not `0.N0-0.N9.md` is an error: a gate that reads a folder must not skip what it does
//!    not recognise.
//!
//! `release_notes::assemble` is unchanged: it reads only the section of the tag being cut, which is always in `CHANGELOG.md`.
//!
//! `release_notes::assemble` (`release_notes.rs`) reads only the section for the tag *being*
//! released — its guarantee is "the version being released has a heading," never "every
//! previously released version still does." That blind spot is exactly where the real defect
//! landed: `5964ad6` ("release: bump workspace to 0.24.0 and add the changelog entry") *replaced*
//! `## 0.23.0 — 2026-08-23` with `## 0.24.0 — ...` instead of inserting above it, and nothing
//! caught it because every release since has only ever read its own section.
//!
//! **Fails loudly on an empty tag list, per RFC 127 §3, rather than passing vacuously** — a gate
//! that cannot fail here would have let the actual defect through regardless of the check below.
//! This is why CI must fetch tags at checkout (`ci.yml`'s own `fetch-tags: true` on every job that
//! runs `cargo test --workspace`, which is what exercises this module): a checkout with no tags
//! must read as "this gate could not run," not as "there was nothing to check."

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use super::{BoundaryError, push};
use crate::error::Result;

/// **Ruled by the architect, RFC 127 §3.3, 2026-09-01: keep this list.** `0.0.1` (no heading of any
/// shape) and `0.1.1` (`## 0.1.1 Housekeeping` -- no ` — DATE` suffix) predate the
/// `## X.Y.Z — DATE` convention, which begins holding at `0.1.2`. The gate exists to catch a
/// regression *against* that convention; these two tags were never in its shape, so there is
/// nothing for the gate to regress on. This is this project's own idiom for exactly this shape
/// (`UNSAFE_EXEMPT_CRATES`, `DECLARED_UNDOCUMENTED`, `RFC114_ADMITTED_BUT_UNWRITTEN`), and entries
/// here are pre-convention tags only -- never a version range, never "everything before X".
///
/// **Self-guarding, per the ruling:** [`check`] verifies each entry here still genuinely lacks a
/// conforming heading, and fails if one does not -- an exemption that has become untrue must break
/// the build until someone deletes it, per `unsafe_boundary.rs`'s own standard: "a control the
/// controlled party can silently remove is a convention, not a control."
const LEGACY_TAGS_WITHOUT_DATED_HEADINGS: &[&str] = &["0.0.1", "0.1.1"];

/// Where the finished blocks of ten releases are, beside `CHANGELOG.md` (the current block).
const HISTORY_DIRECTORY: &str = "changelog";

/// A released tag's own shape (`prikk-release-tag-convention`): unprefixed `X.Y.Z`, three
/// dot-separated non-negative integers, nothing else — this project has never used another tag
/// shape. Anything not matching this is silently excluded from the gate, not failed on: a
/// non-version tag (should one ever exist — an RFC marker, say) is not a released version and has
/// no changelog heading to keep.
fn is_release_tag(name: &str) -> bool {
    let mut parts = name.split('.');
    let Some(major) = parts.next() else {
        return false;
    };
    let Some(minor) = parts.next() else {
        return false;
    };
    let Some(patch) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    [major, minor, patch].iter().all(|component| {
        !component.is_empty() && component.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// Every `## X.Y.Z — DATE` heading's version token, in file order — the same bounded-both-sides
/// match (`"## "` prefix, `" — "` suffix) `release_notes::changelog_section` already uses, so this
/// gate can never disagree with what a real release actually reads. Duplicates are kept, not
/// deduplicated: a duplicate heading for one tag is itself a defect this gate must report, via the
/// count check in [`check`] below.
fn changelog_headings(changelog: &str) -> Vec<&str> {
    changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .filter_map(|rest| rest.split_once(" — "))
        .map(|(version, _date)| version)
        .collect()
}

/// `X.Y.Z` as three numbers, or `None` for any other token (a heading's own text is not a version).
fn release_version(token: &str) -> Option<(u64, u64, u64)> {
    if !is_release_tag(token) {
        return None;
    }
    let mut parts = token.split('.').map(|part| part.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// A block of ten releases: `major.first_minor` to `major.first_minor + 9`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Block {
    major: u64,
    first_minor: u64,
}

impl Block {
    fn of_version((major, minor, _patch): (u64, u64, u64)) -> Self {
        Self {
            major,
            first_minor: minor / 10 * 10,
        }
    }

    /// The first block, `0.0-0.9.md`: the pre-convention headings (and the `PR-` sections) live there.
    const FIRST: Self = Self {
        major: 0,
        first_minor: 0,
    };

    fn file_name(self) -> String {
        format!(
            "{}.{}-{}.{}.md",
            self.major,
            self.first_minor,
            self.major,
            self.first_minor + 9
        )
    }

    fn range(self) -> String {
        format!(
            "{}.{} to {}.{}",
            self.major,
            self.first_minor,
            self.major,
            self.first_minor + 9
        )
    }

    /// `0.N0-0.N9.md` only: the second half is derived, not read, and the name must be spelled exactly as [`Block::file_name`] spells it
    /// (no leading zeros, no other suffix), so two names cannot mean one block.
    fn from_file_name(name: &str) -> Option<Self> {
        let (low, _high) = name.strip_suffix(".md")?.split_once('-')?;
        let (major, first_minor) = low.split_once('.')?;
        let block = Self {
            major: major.parse().ok()?,
            first_minor: first_minor.parse().ok()?,
        };
        (block.first_minor % 10 == 0 && block.file_name() == name).then_some(block)
    }
}

/// One file the gate reads, named as an error names it.
struct Source {
    name: String,
    text: String,
}

/// Every `changelog/*.md`, each with its block, in name order. **A name that is not a block is an error, not a skip** (rule 4): a
/// folder this gate reads must not silently ignore what it does not recognise.
fn history_files(root: &Path, errors: &mut Vec<BoundaryError>) -> Result<Vec<(Block, Source)>> {
    let directory = root.join(HISTORY_DIRECTORY);
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        // No `changelog/` yet: nothing moved, one file to read.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let shown = format!("{HISTORY_DIRECTORY}/{name}");
        let block = Block::from_file_name(&name)
            .filter(|_| entry.file_type().is_ok_and(|kind| kind.is_file()));
        let Some(block) = block else {
            push(
                errors,
                "changelog-history",
                format!(
                    "{shown}: not a block of ten releases -- a file in {HISTORY_DIRECTORY}/ is named `0.N0-0.N9.md` (`0.0-0.9.md` for the \
                     first block), and nothing else belongs there"
                ),
            );
            continue;
        };
        found.push((
            block,
            Source {
                text: std::fs::read_to_string(entry.path())?,
                name: shown,
            },
        ));
    }
    found.sort_by(|left, right| left.1.name.cmp(&right.1.name));
    Ok(found)
}

/// The files (comma-separated) among `found` whose heading token is `tag`, for an error to name.
fn files_with(found: &[(&str, &str)], tag: &str) -> String {
    let mut files: Vec<&str> = found
        .iter()
        .filter(|(_, token)| *token == tag)
        .map(|(file, _)| *file)
        .collect();
    files.dedup();
    files.join(", ")
}

/// Rules 2 and 3: **where a section is**. `CHANGELOG.md` holds one block; a history file holds only its own.
fn check_placement(
    changelog: &Source,
    history: &[(Block, Source)],
    errors: &mut Vec<BoundaryError>,
) {
    // Rule 3: the release headings of CHANGELOG.md all belong to the newest block among them.
    let blocks: std::collections::BTreeSet<Block> = changelog_headings(&changelog.text)
        .into_iter()
        .filter_map(release_version)
        .map(Block::of_version)
        .collect();
    if let Some(newest) = blocks.last().copied().filter(|_| blocks.len() > 1) {
        let older: Vec<Block> = blocks
            .iter()
            .copied()
            .filter(|block| *block != newest)
            .collect();
        push(
            errors,
            "changelog-history",
            format!(
                "{}: holds more than one block of ten releases (the newest is {}; also {}) -- the release that opens a block moves the \
                 finished one into {} in the same commit that writes its own heading",
                changelog.name,
                newest.range(),
                older
                    .iter()
                    .map(|block| block.range())
                    .collect::<Vec<_>>()
                    .join(", "),
                older
                    .iter()
                    .map(|block| format!("{HISTORY_DIRECTORY}/{}", block.file_name()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    // Rule 2: a section is in the right file.
    for (block, source) in history {
        for line in source.text.lines().filter(|line| line.starts_with("## ")) {
            let version = line
                .strip_prefix("## ")
                .and_then(|rest| rest.split_once(" — "))
                .and_then(|(token, _)| release_version(token));
            match version {
                Some(version) if Block::of_version(version) != *block => push(
                    errors,
                    "changelog-history",
                    format!(
                        "{}: `{line}` is in the wrong file -- this file holds {}",
                        source.name,
                        block.range()
                    ),
                ),
                Some(_) => {}
                None if *block != Block::FIRST => push(
                    errors,
                    "changelog-history",
                    format!(
                        "{}: `{line}` is not a release heading, and only {HISTORY_DIRECTORY}/{} holds those (the pre-convention sections and the `PR-` ones)",
                        source.name,
                        Block::FIRST.file_name()
                    ),
                ),
                None => {}
            }
        }
    }
}

pub(super) fn check(root: &Path, errors: &mut Vec<BoundaryError>) -> Result<()> {
    let output = Command::new("git")
        .args(["tag", "--list"])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        push(
            errors,
            "changelog-history",
            format!(
                "git tag --list failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        );
        return Ok(());
    }
    let tags: BTreeSet<&str> = std::str::from_utf8(&output.stdout)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|name| is_release_tag(name))
        .filter(|name| !LEGACY_TAGS_WITHOUT_DATED_HEADINGS.contains(name))
        .collect();

    if tags.is_empty() {
        push(
            errors,
            "changelog-history",
            "no release tags found in this checkout (`git tag --list` matched none shaped like \
             X.Y.Z) -- this gate cannot verify changelog coverage without tags; if this is CI, \
             confirm the checkout step fetches them (`fetch-tags: true`)"
                .to_string(),
        );
        return Ok(());
    }

    let changelog = Source {
        name: "CHANGELOG.md".to_string(),
        text: std::fs::read_to_string(root.join("CHANGELOG.md"))?,
    };
    let history = history_files(root, errors)?;
    // Every heading token with the file it is in, `CHANGELOG.md` first, then `changelog/` in name order.
    let headings: Vec<(&str, &str)> = std::iter::once(&changelog)
        .chain(history.iter().map(|(_, source)| source))
        .flat_map(|source| {
            changelog_headings(&source.text)
                .into_iter()
                .map(|token| (source.name.as_str(), token))
        })
        .collect();

    for exempt_tag in LEGACY_TAGS_WITHOUT_DATED_HEADINGS {
        let count = headings
            .iter()
            .filter(|(_, heading)| *heading == *exempt_tag)
            .count();
        if count != 0 {
            push(
                errors,
                "changelog-history",
                format!(
                    "{exempt_tag}: exemption in LEGACY_TAGS_WITHOUT_DATED_HEADINGS is stale -- \
                     {count} `## {exempt_tag} — DATE` heading(s) now exist, in {}; remove this \
                     tag from the exemption list",
                    files_with(&headings, exempt_tag)
                ),
            );
        }
    }

    for tag in &tags {
        let count = headings
            .iter()
            .filter(|(_, heading)| *heading == *tag)
            .count();
        if count != 1 {
            push(
                errors,
                "changelog-history",
                format!(
                    "{tag}: {count} `## {tag} — DATE` heading(s) in CHANGELOG.md and {HISTORY_DIRECTORY}/ (expected \
                     exactly 1){}",
                    if count == 0 {
                        String::new()
                    } else {
                        format!(": in {}", files_with(&headings, tag))
                    }
                ),
            );
        }
    }
    check_placement(&changelog, &history, errors);
    Ok(())
}

#[cfg(test)]
#[path = "changelog_history/tests.rs"]
mod tests;

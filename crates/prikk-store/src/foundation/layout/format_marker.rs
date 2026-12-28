//! Reading the repository's `.prikk/FORMAT` marker (split out of `layout.rs` when format 8 pushed it past the file-size limit).
//!
//! One function turns the marker's bytes into a [`RepositoryFormat`], or into the refusal that names what
//! the marker held: a format withdrawn long ago, one this binary does not know, or text that is not a
//! number. It is the one place the set of formats a binary reads is written down.

use std::path::Path;

use prikk_error::{PrikkError, Result};

use super::lost_marker::SOUND_COPY;
use super::{
    CURRENT_FORMAT_VERSION, FORMAT_6_VERSION, FORMAT_7_VERSION, FORMAT_8_VERSION, FORMAT_9_VERSION,
    FORMAT_11_VERSION, FORMAT_12_VERSION, RepositoryFormat,
};
use crate::foundation::fsutil::{MutationRoot, read_file_required};

const LEGACY_FORMAT_VERSION: &[u8] = b"1\n";
const LEGACY_FORMAT_2_VERSION: &[u8] = b"2\n";
const LEGACY_FORMAT_3_VERSION: &[u8] = b"3\n";
const LEGACY_FORMAT_4_VERSION: &[u8] = b"4\n";
const LEGACY_FORMAT_5_VERSION: &[u8] = b"5\n";

pub(super) fn read_repository_format(root: &MutationRoot) -> Result<RepositoryFormat> {
    parse_repository_format(&read_file_required(root, Path::new("FORMAT"))?)
}

/// The format a marker's bytes name, or the refusal that names what they hold. (A marker that is absent or empty never gets here at open: `lost_marker.rs`
/// has its own sentence.)
pub(super) fn parse_repository_format(version: &[u8]) -> Result<RepositoryFormat> {
    match version {
        // RFC 114 §5.3 (owner decision): formats 1-5 are not supported. A real released version can
        // still read this one -- 0.19.0 and earlier, confirmed against the release record -- so the
        // message must not claim otherwise; it states withdrawal, not absence.
        LEGACY_FORMAT_VERSION => Err(PrikkError::Integrity(
            "this repository uses format 1, which prikk no longer supports (this version \
             requires format 6, 7, 8, 9, 10, 11 or 12). format-1 support was removed after 0.19.0; migration from \
             format 1 is not supported."
                .to_string(),
        )),
        // RFC 102 Stage 3, design-v1.md §12.1 (owner decision): bump to format 3, reject format-2 at
        // open, no dual-layout bridge. Format 2 was current through the 0.19.0 release (the same
        // release format-1's own rejection message above already points at), so it is the last
        // release able to open a format-2 repository -- established from the release record
        // (`CHANGELOG.md`, `git tag`), not guessed.
        // RFC 114 §5.3: same as format 1's arm -- 0.19.0 genuinely reads format 2 (confirmed against
        // the release record), so this states withdrawal, not absence of a reader.
        LEGACY_FORMAT_2_VERSION => Err(PrikkError::Integrity(
            "this repository uses format 2, which prikk no longer supports (this version \
             requires format 6, 7, 8, 9, 10, 11 or 12). format-2 support was removed after 0.19.0; migration from \
             format 2 is not supported."
                .to_string(),
        )),
        // RFC 102 Stage 4: bump to format 4, reject format-3 at open, no dual-layout bridge --
        // applying Stage 3's own already-ruled policy (design-v1.md §12.1), not a fresh decision (see
        // `RepositoryFormat`'s own doc comment). Unlike format 2, format 3 was never itself the
        // subject of a tagged release (Stage 3 was still pending three-platform CI when Stage 4
        // began) -- no specific "removed after X.Y.Z" version is named here, since none can be
        // verified from the release record yet; naming one would be guessing, which this project's
        // own discipline for these messages does not do.
        // RFC 114 §5.3: unlike formats 1-2, no released version ever shipped format 3 -- the message
        // says so plainly rather than offering a step the product cannot honour.
        LEGACY_FORMAT_3_VERSION => Err(PrikkError::Integrity(
            "this repository uses format 3, which prikk no longer supports (this version \
             requires format 6, 7, 8, 9, 10, 11 or 12). format 3 was never used in a released prikk version; there is \
             no supported migration path."
                .to_string(),
        )),
        // RFC 102 Stage 5, design-v1.md §14.7 (owner decision): bump to format 5, reject format-4 at
        // open, no dual-layout bridge -- format 3's precedent, not format 2's. No release was ever
        // tagged at format 4 either (Stage 4 merged and Stage 5 began before any tag), verified against
        // the release record (`CHANGELOG.md`, `git tag`) rather than assumed from format 3's own
        // no-version precedent -- naming one anyway would be guessing, which this project's own
        // discipline for these messages does not do.
        // RFC 114 §5.3: same as format 3's arm -- format 4 never shipped in a released version either.
        LEGACY_FORMAT_4_VERSION => Err(PrikkError::Integrity(
            "this repository uses format 4, which prikk no longer supports (this version \
             requires format 6, 7, 8, 9, 10, 11 or 12). format 4 was never used in a released prikk version; there is \
             no supported migration path."
                .to_string(),
        )),
        // RFC 102 Stage 6, design-v1.md §15.6 (owner decision): bump to format 6, reject format-5 at
        // open, no dual-layout bridge -- the same precedent again. No release was ever tagged at
        // format 5 either (still 0.19.0, format 2, verified against `git tag` fresh rather than
        // assumed from the format-4 arm's own finding), so no version is named here for the same
        // reason.
        // RFC 114 §5.3: same as formats 3-4's arms -- format 5 never shipped in a released version.
        LEGACY_FORMAT_5_VERSION => Err(PrikkError::Integrity(
            "this repository uses format 5, which prikk no longer supports (this version \
             requires format 6, 7, 8, 9, 10, 11 or 12). format 5 was never used in a released prikk version; there is \
             no supported migration path."
                .to_string(),
        )),
        FORMAT_6_VERSION => Ok(RepositoryFormat::CurrentV6),
        FORMAT_7_VERSION => Ok(RepositoryFormat::V7),
        FORMAT_8_VERSION => Ok(RepositoryFormat::V8),
        FORMAT_9_VERSION => Ok(RepositoryFormat::V9),
        CURRENT_FORMAT_VERSION => Ok(RepositoryFormat::V10),
        FORMAT_11_VERSION => Ok(RepositoryFormat::V11),
        FORMAT_12_VERSION => Ok(RepositoryFormat::V12),
        other => Err(unsupported_format_marker(other)),
    }
}

/// **The format number a marker names, read the one way `open` reads it** (0.62.0 prep P0): [`parse_repository_format`], then [`RepositoryFormat::number`]. `None` for a marker
/// `open` does not read (a withdrawn format, a number this prikk does not know, text). **Nothing else turns marker bytes into a number**: `init` and its refusal used to read the
/// first byte, which at a two-digit format (`10\n`) is 1.
pub(super) fn marker_number(marker: &[u8]) -> Option<u32> {
    parse_repository_format(marker)
        .ok()
        .map(RepositoryFormat::number)
}

/// What a marker that is none of `1\n` … `10\n` holds.
enum Unread {
    /// A well-formed number (ASCII digits, and one `\n` after them at most) this version does not read: **possibly a newer prikk's repository, and never touched.**
    Number(u32),
    /// Anything else: text that is not a number (`x`, ` 8`, `8\r`), or **a number this version reads without its newline** (`8`), or bytes that are not UTF-8. The
    /// marker is damaged; **it is a lost marker whose number is not known** (0.61.0 release prep P4), and `prikk format upgrade` restores it.
    Damaged,
}

fn classify_unread(marker: &[u8]) -> Unread {
    let Ok(text) = std::str::from_utf8(marker) else {
        return Unread::Damaged;
    };
    let digits = text.strip_suffix('\n').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Unread::Damaged;
    }
    match digits.parse::<u32>() {
        // A number this version reads, but not as `N\n` (that arm matched before): its newline is what is missing, or there is more than one.
        Ok(version) if (6..=12).contains(&version) => Unread::Damaged,
        Ok(version) => Unread::Number(version),
        Err(_) => Unread::Damaged,
    }
}

/// Whether `marker`'s bytes are a damaged marker: present, and neither a format this version reads, nor a withdrawn format it names, nor a well-formed number it
/// does not read. **A damaged marker is a lost one** (`lost_marker.rs`).
pub(super) fn is_damaged(marker: &[u8]) -> bool {
    let named = matches!(
        marker,
        LEGACY_FORMAT_VERSION
            | LEGACY_FORMAT_2_VERSION
            | LEGACY_FORMAT_3_VERSION
            | LEGACY_FORMAT_4_VERSION
            | LEGACY_FORMAT_5_VERSION
            | FORMAT_6_VERSION
            | FORMAT_7_VERSION
            | FORMAT_8_VERSION
            | FORMAT_9_VERSION
            | CURRENT_FORMAT_VERSION
            | FORMAT_11_VERSION
            | FORMAT_12_VERSION
    );
    !named && matches!(classify_unread(marker), Unread::Damaged)
}

/// The marker's bytes as the sentence quotes them: **untrimmed and escaped**, so `8` and `8\n\n` read differently and a `\r` or a non-text byte shows. At most the first
/// 64 bytes, then `...` (a marker is a line; a file that is not one is not worth a screen).
fn quoted_marker(marker: &[u8]) -> String {
    const SHOWN: usize = 64;
    let mut out = String::from("\"");
    for &byte in marker.iter().take(SHOWN) {
        match byte {
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(char::from(byte)),
            other => out.push_str(&format!("\\x{other:02x}")),
        }
    }
    if marker.len() > SHOWN {
        out.push_str("...");
    }
    out.push('"');
    out
}

/// The refusal for a damaged marker, **naming what it holds and what a marker must be, and the way out** (the same one a lost marker has: `prikk format upgrade`, or a
/// sound copy), with the kind `damaged-repository`. **The sentence must not contradict itself:** it says the marker is not *well formed* (a number this version reads
/// can be what is damaged), never that the number is not one this version reads.
pub(super) fn damaged_marker_error(marker: &[u8]) -> PrikkError {
    let held = quoted_marker(marker);
    PrikkError::Integrity(format!(
        "the repository format marker .prikk/FORMAT holds {held}, which is not a well-formed format marker (one of 6, 7, 8, 9, 10, 11 or 12 followed by a newline): \
         `prikk format upgrade` verifies the repository and writes format 9, format 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there, format 11 where the chain holds a record that moves a retired key's point earlier, or format 12 where it holds a retirement of an AUTHOR key (the number it held is not known); or {SOUND_COPY}"
    ))
}

/// The refusal for a marker that names a format below 9 over trust files that hold something (0.64.0, A1): **the damaged marker's way out,** with what contradicts it, and the
/// same kind, `damaged-repository`. `files` are named as the sentence quotes them.
pub(super) fn contradicted_marker_error(marker: &[u8], files: &[String]) -> PrikkError {
    let held = quoted_marker(marker);
    let named = files.join(" and ");
    let hold = if files.len() == 1 { "holds" } else { "hold" };
    PrikkError::Integrity(format!(
        "the repository format marker .prikk/FORMAT holds {held}, and {named} {hold} what no format below 9 writes, so the marker is damaged: \
         `prikk format upgrade` verifies the repository and writes format 9, format 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there, format 11 where the chain holds a record that moves a retired key's point earlier, or format 12 where it holds a retirement of an AUTHOR key; or {SOUND_COPY}"
    ))
}

/// A `FORMAT` marker this binary does not read, **naming what it holds** (RFC 156 §5b): a number is reported as that version, anything else is a damaged marker
/// (0.44.0 and earlier said `unsupported format version: 0` whatever the marker held).
pub(super) fn unsupported_format_marker(marker: &[u8]) -> PrikkError {
    match classify_unread(marker) {
        Unread::Number(version) => PrikkError::UnsupportedRepositoryFormat(version),
        Unread::Damaged => damaged_marker_error(marker),
    }
}

//! **The temporary files an atomic replace leaves behind, and who may say their writer is gone** (0.61.0 Series 1 part 4; the scope's §2.4).
//!
//! # The classes, enumerated from the code
//!
//! | class | name | where | writer |
//! |---|---|---|---|
//! | **atomic replace** | `<file>.tmp.<pid>.<writer token>.<random>` (before 0.61.0 `<file>.tmp.<pid>.<random>`) | `.prikk/` (`FORMAT`, and since 0.63.0 `current-branch`, which `init` writes whole), `.prikk/cache/` (`commit-index.v1`, `replay-verified-blocks.v1`, `lifecycle-state.v1`), `.prikk/containers/` (`index.container`) | `write_file_atomically`: `commit`, `seal`, **and `verify`** (the replay-verified record, with no writer lock), `init`/`setup`/`format upgrade` (`FORMAT`), `doctor --rebuild-caches` / `--repair-index` |
//! | object publication (`<id>.pobj.tmp.<pid>.<random>`) | | `containers/<type>/<prefix>/` | **nothing since format 3**: the retired `object temp warnings` counter |
//! | key directory | `<seed or key-id file>.tmp.<pid>.<nanos>` | the user's key directory | `setup`, `key generate`: **no prikk command deletes key material**; `key status` lists it |
//! | durable output | `<file>.tmp-<pid>-<nanos>` | beside a `--output` / `--claims-out` file, in the user's directory | the one command that writes it, in its own run; not in the repository |
//! | extract | `<target>.prikk-extract-tmp` | beside `extract`'s target, in the user's directory | `extract`, in its own run; not in the repository |
//! | ref candidates | `refs/tmp/<key>.tmp` | `.prikk/refs/tmp/` | **nothing since RFC 102 stage 4**; `doctor --remove-ref-candidates` (0.59.0) clears them, saving each |
//!
//! Only the first class is in the repository and written now, so it is the one this module judges. **It is not read by anything:** the destination holds the
//! authoritative bytes (every one of these files is written whole, then renamed over its destination), so a temporary that is removed loses nothing.
//!
//! # The rule
//!
//! A temporary is **judged gone** only when its **name proves it was made on this machine** (the writer token equals this process's: the same machine
//! identity and pid namespace, as the lock judge reads them) **and the pid in the name is not running.** A pid that is running, **a reused one included, keeps
//! the file: the safe direction.** An old-style name, another machine's, or another pid namespace's cannot be judged: it is listed, and cleared only by
//! the person's `--force`, as `unlock` does. See `lock_holder::judge_temp_writer`.

use std::path::Path;

use prikk_error::Result;

use crate::foundation::fsutil::{EntryKind, list_directory};
use crate::foundation::layout::RepositoryLayout;
use crate::lock_holder::{TempUnjudgeable, TempWriter};

/// A temporary file's name, taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TempName {
    /// The file it was a temporary of (`commit-index.v1`).
    pub(crate) stem: String,
    /// The writer's pid.
    pub(crate) pid: u32,
    /// The writer token (16 hex digits), `None` for an old-style name.
    pub(crate) token: Option<String>,
}

fn is_lower_hex(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Take `name` apart if it is `<stem>.tmp.<pid>.<random>` or `<stem>.tmp.<pid>.<token>.<random>` (random: 32 lowercase hex digits; token: 16).
pub(crate) fn parse_temp_name(name: &str) -> Option<TempName> {
    let at = name.rfind(".tmp.")?;
    let (stem, rest) = (name.get(..at)?, name.get(at + ".tmp.".len()..)?);
    if stem.is_empty() {
        return None;
    }
    let mut parts = rest.split('.');
    let pid_text = parts.next()?;
    if pid_text.is_empty() || !pid_text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pid: u32 = pid_text.parse().ok()?;
    let first = parts.next()?;
    let second = parts.next();
    if parts.next().is_some() {
        return None;
    }
    match second {
        None if is_lower_hex(first, 32) => Some(TempName {
            stem: stem.to_string(),
            pid,
            token: None,
        }),
        Some(random) if is_lower_hex(first, 16) && is_lower_hex(random, 32) => Some(TempName {
            stem: stem.to_string(),
            pid,
            token: Some(first.to_string()),
        }),
        _ => None,
    }
}

/// One temporary file the scan found, and what is known of its writer.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempFile {
    /// The path relative to the repository's `.prikk` directory, spelled with `/`.
    pub relative: String,
    /// The file it was a temporary of.
    pub stem: String,
    /// The pid in its name.
    pub pid: u32,
    /// `None` when its writer is judged gone; otherwise why it cannot be judged.
    pub unjudgeable: Option<TempUnjudgeable>,
}

/// What the scan found: the temporaries whose writer is judged gone, and the ones that cannot be judged. **A live writer's temporary is in neither.**
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TempFindings {
    /// Made on this machine by a pid that is not running: cannot be in use.
    pub stale: Vec<TempFile>,
    /// Not provably gone: an old-style name, another machine or pid namespace, a machine identity that cannot be read, a pid the system would not say.
    pub unjudgeable: Vec<TempFile>,
}

/// The directories an atomic replace writes into, relative to `.prikk` (the empty path is `.prikk` itself).
const DIRECTORIES: [&str; 3] = ["", "cache", "containers"];

/// Scan the three directories (non-recursively) for temporaries and judge each one's writer. Reads names only; writes nothing.
///
/// # Errors
/// A directory that cannot be listed.
pub(crate) fn scan_temp_files(layout: &RepositoryLayout) -> Result<TempFindings> {
    let root = layout.repository_mutation_root();
    let mut findings = TempFindings::default();
    for directory in DIRECTORIES {
        let relative = Path::new(directory);
        let entries = match list_directory(root, relative) {
            Ok(entries) => entries,
            // A missing directory (a repository without a cache yet) holds no temporary.
            Err(error) if directory.is_empty() => return Err(error),
            Err(_) => continue,
        };
        let mut entries: Vec<_> = entries
            .into_iter()
            .filter(|entry| entry.kind == EntryKind::Regular)
            .collect();
        entries.sort_by(|a, b| a.name.as_encoded_bytes().cmp(b.name.as_encoded_bytes()));
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            let Some(parsed) = parse_temp_name(name) else {
                continue;
            };
            let path = if directory.is_empty() {
                name.to_string()
            } else {
                format!("{directory}/{name}")
            };
            let mut file = TempFile {
                relative: path,
                stem: parsed.stem,
                pid: parsed.pid,
                unjudgeable: None,
            };
            match crate::lock_holder::judge_temp_writer_here(parsed.pid, parsed.token.as_deref()) {
                TempWriter::Gone => findings.stale.push(file),
                TempWriter::Running => {}
                TempWriter::Unjudgeable(why) => {
                    file.unjudgeable = Some(why);
                    findings.unjudgeable.push(file);
                }
            }
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests;

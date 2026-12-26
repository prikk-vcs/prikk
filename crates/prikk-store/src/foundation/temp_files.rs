//! **The temporary files an atomic replace leaves behind, and who may say their writer is gone** (0.61.0 Series 1 part 4; the scope's §2.4).
//!
//! # The classes, enumerated from the code
//!
//! **The worktree's temporaries are a class of their own** (0.63.0 Series 3e): beside a file that `branch switch`, a checkout, an adopting import or a command that moves the current
//! branch was writing. Their name was `<file>.tmp.<pid>.<random>`, with no token, through 0.70.0, and is `<file>.tmp.<pid>.<writer token>.<random>` since 0.71.0 Series 3e, so a leftover can be
//! judged as a `.prikk` one is. The scan above does not look at them ([`scan_worktree_temp_files`] does, for `doctor --remove-stale-temps` only, and only beside a tracked file). The run that
//! writes the file again removes one whose bytes are a prefix of what it writes ([`remove_leftover_worktree_temporaries`]), and `commit` records none
//! ([`refuse_to_author_worktree_temporaries`]).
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

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::Path;

use prikk_error::{PrikkError, Result};

use crate::foundation::fsutil::{
    EntryKind, MutationRoot, list_directory, read_file_if_exists, remove_worktree_file_required,
    stat_file_state_if_exists,
};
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

/// The file a **worktree** temporary was written for, if `path` (a name, or a repository path) has exactly that shape: `<target>.tmp.<pid>.<writer token>.<32 lowercase hex>`
/// (0.71.0 Series 3e: the name a `.prikk` writer's temporary has, the token being 16 lowercase hex digits), or the shape before it, `<target>.tmp.<pid>.<32 lowercase hex>`
/// (0.63.0 through 0.70.0, which cannot be judged), to the end.
pub(crate) fn worktree_temporary_target(path: &str) -> Option<&str> {
    let (target, rest) = path.rsplit_once(".tmp.")?;
    let (pid, after_pid) = rest.split_once('.')?;
    let random = match after_pid.split_once('.') {
        Some((token, random)) if is_lower_hex(token, 16) => random,
        Some(_) => return None,
        None => after_pid,
    };
    let shaped = !target.is_empty()
        && !target.ends_with('/')
        && !pid.is_empty()
        && pid.bytes().all(|b| b.is_ascii_digit())
        && is_lower_hex(random, 32);
    shaped.then_some(target)
}

/// **The run that writes a file removes what a stopped run left of that file** (0.63.0 Series 3e F9 (a)): beside each path of `writes` (the path and the bytes about to
/// be written there), a regular file of [`worktree_temporary_target`]'s shape for it, **only when its bytes are a prefix of those bytes**, so nothing goes that the
/// repository does not hold, **and only when the repository does not track that path**: `held` answers every path it does, asked once and only when there is a
/// candidate; `None` (it cannot be known) removes nothing. A history can hold a file of the shape (0.62.0 committed one after a kill), and that is a file, not a
/// leftover. Any other sibling stays, and `commit` refuses a new one by name. Best effort: a listing, a read or a removal that fails leaves the file and
/// never fails the write. Returns how many were removed.
pub(crate) fn remove_leftover_worktree_temporaries<'a>(
    root: &MutationRoot,
    writes: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    held: impl FnOnce() -> Option<BTreeSet<String>>,
) -> usize {
    let mut by_directory: BTreeMap<&Path, BTreeMap<&str, &[u8]>> = BTreeMap::new();
    for (path, bytes) in writes {
        let path = Path::new(path);
        if let Some(name) = path.file_name().and_then(OsStr::to_str) {
            let directory = path.parent().unwrap_or_else(|| Path::new(""));
            by_directory
                .entry(directory)
                .or_default()
                .insert(name, bytes);
        }
    }
    let mut leftovers = Vec::new();
    for (directory, targets) in by_directory {
        // A directory that is not there yet holds nothing left behind.
        let Ok(entries) = list_directory(root, directory) else {
            continue;
        };
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            let Some(bytes) = worktree_temporary_target(name).and_then(|of| targets.get(of)) else {
                continue;
            };
            if entry.kind != EntryKind::Regular {
                continue;
            }
            let relative = directory.join(name);
            // The size first, so a larger file of this name is never read.
            let fits = matches!(
                stat_file_state_if_exists(root, &relative),
                Ok(Some(stat)) if stat.size <= bytes.len() as u64
            );
            let is_prefix = fits
                && matches!(
                    read_file_if_exists(root, &relative),
                    Ok(Some(held)) if bytes.starts_with(&held)
                );
            if is_prefix {
                // The repository's spelling of the path (`/`), as the sets of tracked paths hold it.
                let spelled = match directory.to_str() {
                    Some("") => name.to_string(),
                    Some(directory) => format!("{directory}/{name}"),
                    None => continue,
                };
                leftovers.push((spelled, relative));
            }
        }
    }
    if leftovers.is_empty() {
        return 0;
    }
    let Some(held) = held() else {
        return 0;
    };
    leftovers
        .into_iter()
        .filter(|(spelled, relative)| {
            !held.contains(spelled) && remove_worktree_file_required(root, relative).is_ok()
        })
        .count()
}

/// **No commit records a worktree temporary** (0.63.0 Series 3e F9 (c)): refuse, before anything is written, if a path about to be authored as a **new** file has the
/// shape. It covers what no finishing run removes: a leftover of an earlier release, of a switch that was not run again, or one whose bytes are not provably prikk's.
pub(crate) fn refuse_to_author_worktree_temporaries<'a>(
    new_paths: impl IntoIterator<Item = &'a str>,
) -> Result<()> {
    let found: Vec<(&str, &str)> = new_paths
        .into_iter()
        .filter_map(|path| worktree_temporary_target(path).map(|target| (path, target)))
        .collect();
    let said = match found.as_slice() {
        [] => return Ok(()),
        [(path, target)] => format!(
            "{path} is a temporary file prikk leaves when it is stopped while writing {target}; delete it, or rename it if it is yours"
        ),
        several => format!(
            "{} files are temporaries prikk leaves when it is stopped while writing a file: {}; delete them, or rename any that is yours",
            several.len(),
            several
                .iter()
                .map(|(path, target)| format!("{path} (left while writing {target})"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Err(PrikkError::Precondition(format!(
        "refusing to commit: {said} (nothing was written)"
    )))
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
    /// 0.71.0 Series 3e: the file is in the **worktree** (`relative` is then the repository path, not a path below `.prikk`): a temporary a stopped checkout, import or switch left
    /// beside a file the repository tracks. The scan lists it; only [`scan_worktree_temp_files`] finds one.
    pub in_worktree: bool,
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
                in_worktree: false,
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

/// **The worktree's own temporaries** (0.71.0 Series 3e): a temporary a stopped worktree write (`bundle import --adopt`, `archive import --adopt`, `branch switch`, a checkout) left
/// beside a file **the repository tracks** (`tracked`: the current branch's paths and the recorded baseline's), judged as a `.prikk` temporary is. It is found by its name
/// alone and **only** in the directories that hold a tracked path, so a worktree of many untracked files is not walked; a name the repository itself tracks is a file, not a
/// leftover. Reads names only; writes nothing. A directory that cannot be listed is skipped (best effort: this is a listing, not a judgement of the repository).
///
/// `stale` is a temporary whose name proves it was made on this machine by a pid that is not running; `unjudgeable` is every other (0.63.0 through 0.70.0 wrote no token, so their
/// leftovers are always here). **A live writer's temporary is in neither.** The worktree's files are the person's, so the removal verb never removes an `unjudgeable` one,
/// `--force` included.
pub(crate) fn scan_worktree_temp_files(
    layout: &RepositoryLayout,
    tracked: &BTreeSet<String>,
) -> TempFindings {
    let root = layout.worktree_mutation_root();
    let mut directories: BTreeSet<&str> = BTreeSet::new();
    for path in tracked {
        let mut directory = path.as_str();
        // Every directory above a tracked path, nearest first, until the root (`""`).
        loop {
            directory = directory.rsplit_once('/').map_or("", |(parent, _)| parent);
            if !directories.insert(directory) || directory.is_empty() {
                break;
            }
        }
    }
    let mut findings = TempFindings::default();
    for directory in directories {
        let Ok(entries) = list_directory(root, Path::new(directory)) else {
            continue;
        };
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            if entry.kind != EntryKind::Regular {
                continue;
            }
            let Some(parsed) = parse_temp_name(name) else {
                continue;
            };
            let spelled = |name: &str| {
                if directory.is_empty() {
                    name.to_string()
                } else {
                    format!("{directory}/{name}")
                }
            };
            let (path, target) = (spelled(name), spelled(&parsed.stem));
            if !tracked.contains(&target) || tracked.contains(&path) {
                continue;
            }
            let mut file = TempFile {
                relative: path,
                stem: parsed.stem,
                pid: parsed.pid,
                unjudgeable: None,
                in_worktree: true,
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
    findings.stale.sort_by(|a, b| a.relative.cmp(&b.relative));
    findings
        .unjudgeable
        .sort_by(|a, b| a.relative.cmp(&b.relative));
    findings
}

#[cfg(test)]
mod tests;

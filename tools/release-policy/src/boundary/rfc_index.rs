//! The RFC index gate: every RFC file in `rfcs/proposed/`, `rfcs/accepted/`, `rfcs/done/` and `rfcs/archive/` has **exactly one row**
//! in `rfcs/README.md`, in the table that sits under the heading of its own folder.
//!
//! A row is a table line whose second cell (the title) links to `./<folder>/<file>.md`. Three RFCs had no row, and finished ones stood
//! under *Proposed*; nothing noticed, because the index is prose around tables and no gate read it. The check reads only the first
//! link of the title cell: a status cell may name any file (`superseded by RFC 102`) without being a second row for it.
//!
//! Failures, each naming the file: no row; a row in the table of another folder; two rows; a row for a file that does not exist.
//! A folder that cannot be read, or an index with none of the four tables, fails too: a gate that parsed nothing must not pass.

use std::collections::BTreeMap;
use std::path::Path;

use super::{BoundaryError, push};

const INDEX: &str = "rfcs/README.md";
const CATEGORY: &str = "rfc-index";
/// The four folders that hold RFC files, with the heading of the table that lists them.
const FOLDERS: [(&str, &str); 4] = [
    ("proposed", "## Proposed"),
    ("accepted", "## Accepted"),
    ("done", "## Done"),
    ("archive", "## Archive"),
];

/// `(section folder, file name)` of every table row of the index, from the first link of the row's title cell.
fn rows(index: &str) -> Vec<(String, String)> {
    let mut section: Option<&str> = None;
    let mut out = Vec::new();
    for line in index.lines() {
        if line.starts_with("## ") {
            section = FOLDERS
                .iter()
                .find(|(_, heading)| line.trim_end() == *heading)
                .map(|(folder, _)| *folder);
            continue;
        }
        let Some(folder) = section else {
            continue;
        };
        if !line.starts_with('|') {
            continue;
        }
        // The title cell is the second one: `| ID | [Title](./folder/file.md) | Status |`.
        let Some(title) = line.split('|').nth(2) else {
            continue;
        };
        let Some(start) = title.find("](./") else {
            continue;
        };
        let target = &title[start + 4..];
        let Some(end) = target.find(')') else {
            continue;
        };
        let target = &target[..end];
        let target = target.split('#').next().unwrap_or(target);
        if let Some((linked_folder, file)) = target.split_once('/') {
            // A row is filed under the folder of its section; the link says which folder the file is in.
            out.push((format!("{folder}/{linked_folder}"), file.to_owned()));
        }
    }
    out
}

pub(super) fn check(root: &Path, errors: &mut Vec<BoundaryError>) {
    let Ok(index) = std::fs::read_to_string(root.join(INDEX)) else {
        push(errors, CATEGORY, format!("{INDEX}: unreadable"));
        return;
    };
    let rows = rows(&index);
    if rows.is_empty() {
        push(
            errors,
            CATEGORY,
            format!(
                "{INDEX}: no table row found under {:?} -- the gate parsed nothing",
                FOLDERS.map(|(_, heading)| heading)
            ),
        );
        return;
    }
    // (folder of the file, file) -> the sections its rows are in
    let mut by_file: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (pair, file) in rows {
        let (section, folder) = pair.split_once('/').unwrap_or((pair.as_str(), ""));
        by_file
            .entry((folder.to_owned(), file))
            .or_default()
            .push(section.to_owned());
    }
    for (folder, _) in FOLDERS {
        let location = format!("rfcs/{folder}");
        let Ok(read_dir) = std::fs::read_dir(root.join(&location)) else {
            push(
                errors,
                CATEGORY,
                format!("{location}: directory unreadable"),
            );
            continue;
        };
        let mut files: Vec<String> = read_dir
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".md"))
            .collect();
        files.sort();
        for file in files {
            match by_file.get(&(folder.to_owned(), file.clone())) {
                None => push(
                    errors,
                    CATEGORY,
                    format!("{location}/{file} has no row in {INDEX}"),
                ),
                Some(sections) if sections.len() > 1 => push(
                    errors,
                    CATEGORY,
                    format!("{location}/{file} has {} rows in {INDEX}", sections.len()),
                ),
                Some(sections) if sections.first().map(String::as_str) != Some(folder) => push(
                    errors,
                    CATEGORY,
                    format!(
                        "{location}/{file} has its row under the heading of rfcs/{}, not of rfcs/{folder}",
                        sections.first().map_or("", String::as_str)
                    ),
                ),
                Some(_) => {}
            }
        }
    }
    for (folder, file) in by_file.keys() {
        if !FOLDERS.iter().any(|(name, _)| name == folder) {
            push(
                errors,
                CATEGORY,
                format!(
                    "{INDEX}: a row links to ./{folder}/{file}, which is not one of the four RFC folders"
                ),
            );
        } else if !root.join("rfcs").join(folder).join(file).is_file() {
            push(
                errors,
                CATEGORY,
                format!("{INDEX}: a row links to rfcs/{folder}/{file}, which does not exist"),
            );
        }
    }
}

#[cfg(test)]
#[path = "rfc_index/tests.rs"]
mod tests;

//! **Every production site that creates a file AND writes content into it is judged** (0.63.0 Series 3 D3; the class behind 067's `current-branch`).
//!
//! `create_new_file_required` creates a name exclusively and then writes: a kill between the two leaves an EMPTY file under that name. For a file whose reader
//! treats empty as "nothing" that is harmless; for `.prikk/current-branch` it was a repository no command could use (0.59.0 K4 fixed exactly this for `FORMAT` and
//! missed the one other file `init` wrote with content). **A rule over a class must check every member**, so this scan lists every production call that can create
//! with content and holds the list: **a new site is a red test until a person has judged it.**
//!
//! **What counts as a site:** a call of `create_new_file_required(`, `rewrite_in_place_or_create_required(` (its absent-file branch is a create-then-write) or
//! `create_if_absent(` in production code whose **last argument is not the literal `&[]`**. A site that creates an EMPTY file is not in the class (a kill leaves what
//! the call meant to leave).
//!
//! **The table below is the judgement, measured** (the CLI tests in `verify_and_doctor/v063s3d3_the_content_creators.rs` run each row's state and the command that
//! clears it). Each row: *what a kill between the create and the write leaves* / *who reads it* / *which command clears it*.
//!
//! | site | file | a kill leaves | reader | cleared by |
//! |---|---|---|---|---|
//! | `rename_declaration.rs` (`overwrite_declaration_bytes`) | `active/<s>/declarations`, only when absent | empty = a fresh repository's own state | reads empty as no declarations | nothing to clear: `commit` and `mv` work |
//! | `recovery_log.rs` (`append`) | `recovery/log`, first save only | empty, or a prefix of one frame | the listing names a torn tail ("a save was interrupted before its truncate, so nothing was removed") | nothing to clear: `verify` 0, `commit` works; the next save appends |
//! | `fsutil/anchored.rs` (`rewrite_in_place_or_create_required`) | the file's absent branch; callers are the three rows below | see below | see below | see below |
//! | `worktree_baseline.rs` | `worktree.baseline`, only when absent | empty record = no record | `commit` works; `status` and `doctor` say nothing | `branch switch <current branch>` writes it (0.57.0 step 1c) |
//! | `branch_switch.rs` (`write_current_branch`) | `current-branch`, only when absent (a pre-RFC-151 repository), **under the switch marker** | empty pointer, marker set | `commit` refuses, naming the switch | the switch the refusal names, run again |
//! | `doctor/restore_queue_target.rs` | `active/<s>/ref-name`, only when absent | empty = a queue with no owner | `commit` and `seal` refuse, naming `--restore-queue-target` | the same verb, run again |
//! | `commit_boundary/witness.rs` (`write_witness_in_place`) | `active/<s>/witness`, only when absent | empty = no witness | read as none; `verify` 0 | the next `commit` writes it |
//! | `recovery_log/restore.rs` (`Act::Create`) | a removed ref candidate, recreated by `--recovery-restore` | an empty file the restore created | the restore itself: "empty, as an interrupted restore leaves a file it created and did not write" | `--recovery-restore <id>` again |
//! | `foundation/layout.rs` (`create_if_absent`) | forwards its bytes | | | every caller passes `&[]`; this scan holds that (a caller with content is a red site) |
//!
//! **No longer a site (0.70.0 Series 4d):** the archive import's journal, `import/journal`. It used to be removed and created again with its bytes by every import (a kill between the create and
//! the write left an empty one, which reads as no import in progress). **`init` creates it empty now, and an older repository's first write command does** (`ensure_write_state`, the `&[]` of
//! `create_if_absent`, which is not a site); the import writes into the file that is there (`write_journal`) and never creates it. A write cut short is a torn journal, which is **not**
//! this class (a prefix of the journal, not an empty file): `read_journal` refuses it and `doctor` names it. `v063s3d3_the_content_creators.rs` still runs an empty journal through the binary.
//!
//! **Not in the class, and why:** a kill model that tears a single `write` of a whole buffer (power loss) is the durability classes' (the sweep kills between syscalls).
//! **A site no command clears is converted** (temporary file and rename, or framing its reader tolerates), as `init`'s `current-branch` was in D2; none of the rows above
//! needs it.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use crate::test_gates::source_classification::is_test_source;
use std::path::{Path, PathBuf};

/// The callees that create a file and may write content into it.
const CALLEES: [&str; 3] = [
    "create_new_file_required",
    "rewrite_in_place_or_create_required",
    "create_if_absent",
];

/// **The judged sites**: (file under `crates/prikk-store/src/`, callee, how many content sites it has). Each is a row of the table above.
const JUDGED: &[(&str, &str, usize)] = &[
    ("rename_declaration.rs", "create_new_file_required", 1),
    ("recovery_log.rs", "create_new_file_required", 1),
    (
        "foundation/fsutil/anchored.rs",
        "create_new_file_required",
        1,
    ),
    (
        "worktree_baseline.rs",
        "rewrite_in_place_or_create_required",
        1,
    ),
    ("branch_switch.rs", "rewrite_in_place_or_create_required", 1),
    (
        "doctor/restore_queue_target.rs",
        "rewrite_in_place_or_create_required",
        1,
    ),
    ("commit_boundary/witness.rs", "create_new_file_required", 1),
    ("recovery_log/restore.rs", "create_new_file_required", 1),
    ("foundation/layout.rs", "create_new_file_required", 1),
];

/// One production call.
#[derive(Debug, PartialEq, Eq)]
struct Call {
    callee: &'static str,
    line: usize,
    /// The last argument, whitespace removed.
    last_argument: String,
}

/// Every call of a [`CALLEES`] name in `text`, outside comments, definitions, imports and the file's trailing `#[cfg(test)]` module.
fn calls_in(text: &str) -> Vec<Call> {
    let mut calls = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut index = 0;
    let mut previous_was_cfg_test = false;
    while index < lines.len() {
        let trimmed = lines[index].trim();
        if previous_was_cfg_test && (trimmed.starts_with("mod tests") || trimmed == "mod tests;") {
            break;
        }
        previous_was_cfg_test = trimmed == "#[cfg(test)]";
        if trimmed.starts_with("//") || trimmed.contains("fn ") || trimmed.starts_with("use ") {
            index += 1;
            continue;
        }
        for callee in CALLEES {
            let needle = format!("{callee}(");
            let mut from = 0;
            while let Some(found) = lines[index][from..].find(&needle) {
                let start = from + found;
                // A longer name that ends in the callee (`xcreate_if_absent(`) is not it.
                let boundary = start == 0
                    || !lines[index].as_bytes()[start - 1].is_ascii_alphanumeric()
                        && lines[index].as_bytes()[start - 1] != b'_';
                from = start + needle.len();
                if !boundary {
                    continue;
                }
                let mut depth = 1usize;
                let mut argument = String::new();
                let mut previous = String::new();
                let mut last = String::new();
                let mut row = index;
                let mut column = from;
                'collect: while let Some(line) = lines.get(row) {
                    for character in line[column.min(line.len())..].chars() {
                        match character {
                            '(' | '[' | '{' => {
                                depth += 1;
                                argument.push(character);
                            }
                            ')' | ']' | '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    // A trailing comma leaves the last argument in `previous`.
                                    last = if argument.is_empty() {
                                        previous.clone()
                                    } else {
                                        argument.clone()
                                    };
                                    break 'collect;
                                }
                                argument.push(character);
                            }
                            ',' if depth == 1 => {
                                if !argument.is_empty() {
                                    previous = std::mem::take(&mut argument);
                                }
                            }
                            c if c.is_whitespace() => {}
                            c => argument.push(c),
                        }
                    }
                    row += 1;
                    column = 0;
                }
                calls.push(Call {
                    callee: CALLEES
                        .iter()
                        .find(|name| **name == callee)
                        .copied()
                        .unwrap(),
                    line: index + 1,
                    last_argument: last,
                });
            }
        }
        index += 1;
    }
    calls
}

fn production_files(root: &Path) -> Vec<PathBuf> {
    let src = root.join("crates/prikk-store/src");
    let mut all = Vec::new();
    collect(&src, &mut all);
    all.into_iter()
        .filter(|path| !is_test_source(path.strip_prefix(&src).unwrap_or(path)))
        .collect()
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}

/// **The gate.** The content sites found equal the judged list, file by file and callee by callee: a new one is unjudged, a judged one that is gone is stale.
///
/// **Control:** add `create_new_file_required(root, path, b"x")` to any production function, and this names its file; remove `rewrite_in_place_or_create_required`
/// from `worktree_baseline.rs`, and it names the stale row.
#[test]
fn every_site_that_creates_a_file_with_content_is_judged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/prikk-store -> workspace root")
        .to_path_buf();
    let src = root.join("crates/prikk-store/src");
    let mut found: std::collections::BTreeMap<(String, &'static str), usize> =
        std::collections::BTreeMap::new();
    for path in production_files(&root) {
        let text = std::fs::read_to_string(&path).expect("reading a production source");
        let relative = path
            .strip_prefix(&src)
            .expect("under src/")
            .to_string_lossy()
            .replace('\\', "/");
        for call in calls_in(&text) {
            if call.last_argument != "&[]" {
                *found.entry((relative.clone(), call.callee)).or_default() += 1;
            }
        }
    }
    let judged: std::collections::BTreeMap<(String, &'static str), usize> = JUDGED
        .iter()
        .map(|(file, callee, count)| (((*file).to_string(), *callee), *count))
        .collect();
    let unjudged: Vec<_> = found
        .iter()
        .filter(|(key, count)| judged.get(*key) != Some(count))
        .collect();
    let stale: Vec<_> = judged
        .iter()
        .filter(|(key, count)| found.get(*key) != Some(count))
        .collect();
    assert!(
        unjudged.is_empty() && stale.is_empty(),
        "a production site that creates a file with content is not in the judged list, or a judged one is gone (judge it: what a kill between the create and the \
         write leaves, who reads it, which command clears it; convert it if none does -- see this file's table).\n  found, not judged (or judged with another count): \
         {unjudged:?}\n  judged, not found: {stale:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::calls_in;

    /// The scanner reads a multi-line call's last argument, skips comments, definitions, imports and the test module, and tells an empty file from content.
    /// **Perturb:** compare against `"&[]"` with the first argument instead of the last, and the multi-line case goes red.
    #[test]
    fn the_scanner_reads_the_last_argument_of_a_call() {
        let text = "use x::create_new_file_required;\n\
            // create_new_file_required(root, path, b\"x\")\n\
            fn create_if_absent(a: A, b: &[u8]) {\n\
                create_new_file_required(root, path, &[])?;\n\
                create_new_file_required(\n        root,\n        &relative,\n        &framed,\n    )?;\n\
                let x = xcreate_if_absent(a, b\"x\");\n\
                rewrite_in_place_or_create_required(r, &p, ref_name.as_bytes())?;\n\
            }\n\
            #[cfg(test)]\nmod tests {\n    fn t() { create_new_file_required(r, p, b\"t\"); }\n}\n";
        let calls = calls_in(text);
        let seen: Vec<(&str, &str)> = calls
            .iter()
            .map(|call| (call.callee, call.last_argument.as_str()))
            .collect();
        assert_eq!(
            seen,
            vec![
                ("create_new_file_required", "&[]"),
                ("create_new_file_required", "&framed"),
                ("rewrite_in_place_or_create_required", "ref_name.as_bytes()"),
            ],
            "{calls:?}"
        );
    }
}

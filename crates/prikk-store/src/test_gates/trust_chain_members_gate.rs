//! **The trust chain's members, as lists** (0.63.0 Series 2, A0; RFC 172 §11.3): every function that appends a chain record, every function that checks the chain against its
//! witness (and, from A3, its anchor), and every entry that derives the adopted set. **A new member fails here until it is added to a list, and a list says what the member must do.**
//!
//! This is the class rule (*"check every member"*): the anchor is a second witness written by the one chain append and checked wherever the witness is, so a writer that
//! skipped the anchor, or a checker that read the witness alone, would be a hole that no loss test in this crate reaches. A text scan of production sources, like
//! `require_progress_scan`: it skips test files by path component (`source_classification`) and comment lines.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use crate::test_gates::source_classification::is_test_source;
use std::path::{Path, PathBuf};

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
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

/// The lines of a file before its own test module (`#[cfg(test)]` directly above `mod tests` or a `#[path …tests…]`; production files here declare it last).
fn production_lines(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let end = lines
        .iter()
        .enumerate()
        .find(|(index, line)| {
            line.trim() == "#[cfg(test)]"
                && lines.get(index + 1).is_some_and(|next| {
                    let next = next.trim_start();
                    next.starts_with("mod tests")
                        || (next.starts_with("#[path") && next.contains("tests"))
                })
        })
        .map_or(lines.len(), |(index, _)| index);
    lines.into_iter().take(end).collect()
}

/// Production files (relative to `src/`, `/`-joined) whose code lines contain `needle`, excluding `own`, the file that defines it.
fn files_containing(needle: &str, own: &[&str]) -> Vec<String> {
    let root = source_root();
    let mut all = Vec::new();
    collect(&root, &mut all);
    let mut found: Vec<String> = all
        .into_iter()
        .filter_map(|path| {
            let relative = path.strip_prefix(&root).unwrap().to_path_buf();
            if is_test_source(&relative) {
                return None;
            }
            let name = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if own.contains(&name.as_str()) {
                return None;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            production_lines(&text)
                .iter()
                .any(|line| !line.trim_start().starts_with("//") && line.contains(needle))
                .then_some(name)
        })
        .collect();
    found.sort();
    found
}

/// **Every appender of the chain.** `append_record` is the one function that appends a record (the chain, then the witness, and from A2 the anchor, in that order); these are
/// its callers. **A new caller fails this test**, and the person adding it adds the file here and says how the writer completes the anchor first.
#[test]
fn the_chain_has_exactly_these_appenders() {
    assert_eq!(
        files_containing("append_record(", &["trust_chain/container.rs"]),
        [
            "trust.rs",
            "trust_retirement/apply.rs",
            "trust_retirement/transfer.rs"
        ]
    );
}

/// **The anchor is written in two places and only two** (0.63.0 A2, RFC 172 §11.3): one record at a time by the chain's one append (`append_record`, after the chain and the witness),
/// and whole, from the witness, by `format upgrade`. **A writer that appended the chain without the anchor, or wrote the anchor on its own, would be one the check cannot hold.**
#[test]
fn the_anchor_is_written_by_exactly_these_functions() {
    assert_eq!(
        files_containing("append_anchor(", &["trust_chain/anchor.rs"]),
        ["trust_chain/container.rs"]
    );
    assert_eq!(
        files_containing("write_anchor_whole(", &["trust_chain/anchor.rs"]),
        ["format_upgrade.rs"]
    );
    assert_eq!(
        files_containing("trust_anchor_container_path", &[]),
        [
            "doctor/repair_tails.rs",
            "foundation/layout/init_set.rs",
            "foundation/layout/trust_paths.rs",
            "recovery_log.rs",
            "trust_chain/anchor.rs"
        ],
        "the layout defines the anchor's path, `init` makes the file, `anchor.rs` reads and writes it, `doctor --repair-tails` truncates a torn tail of it, and the recovery log's list says a restore may write it back (Series 2b, F2)"
    );
}

/// **Nothing else writes the chain's file.** The files that name its path: the layout (the definition), the recovery log (its list of what a restore may copy), `doctor
/// --repair-tails` (the truncation of a torn tail), and the container itself (the append). A writer elsewhere would be one the witness and the anchor never saw.
#[test]
fn only_these_files_name_the_chains_path() {
    assert_eq!(
        files_containing("trust_transitions_container_path", &[]),
        [
            "doctor/repair_tails.rs",
            "foundation/layout.rs",
            "recovery_log.rs",
            "trust_chain/container.rs"
        ]
    );
}

/// **Every place the chain is held to its witness.** The derivation (every reader and writer of the adopted set goes through it) and `trust import`'s own check of a stage.
#[test]
fn the_witness_check_is_made_in_exactly_these_places() {
    assert_eq!(
        files_containing("check_witness(", &[]),
        ["trust_chain/derive.rs"]
    );
    assert_eq!(
        files_containing("witness::check(", &["trust_chain/witness.rs"]),
        ["trust_retirement/transfer.rs"]
    );
}

/// **Every place the chain is held to its anchor** (format 10): the derivation, and `trust import`'s own check of a stage. The rule is the witness's (`check_against`), so the
/// calls with the anchor's words are the places, and no other file reads the anchor's records to compare them with the chain.
#[test]
fn the_anchor_check_is_made_in_exactly_these_places() {
    assert_eq!(
        files_containing("ANCHOR_WORDS", &["trust_chain/witness.rs"]),
        [
            "trust_chain/anchor.rs",
            "trust_chain/derive.rs",
            "trust_retirement/transfer.rs"
        ],
        "`anchor.rs` is the writers' check, before an append"
    );
    assert_eq!(
        files_containing("replay_anchor(", &["trust_chain/anchor.rs"]),
        ["trust_chain/derive.rs", "trust_retirement/transfer.rs"]
    );
}

/// **Every entry that derives the adopted set.** `derive_input` and `TrustInput::read` are the one derivation, and `derive_detailed` is how `verify` and `doctor` ask it for a
/// defect as a value; every other reader goes through `derive_trust_set`. **A second derivation, or a reader of the chain that is not one of these, would sit beside the
/// witness check and the anchor check instead of behind them.**
#[test]
fn the_adopted_set_is_derived_in_exactly_these_places() {
    assert_eq!(
        files_containing("TrustInput::read(", &[]),
        ["trust_chain/derive.rs"]
    );
    assert_eq!(
        files_containing("derive_input(", &[]),
        ["trust_chain/derive.rs", "trust_retirement/transfer.rs"]
    );
    assert_eq!(
        files_containing("derive_detailed(", &[]),
        ["history_gate/verifier.rs", "trust_chain/derive.rs"]
    );
    assert_eq!(
        files_containing("replay_transitions(", &["trust_chain/container.rs"]),
        [
            "trust_chain/anchor.rs",
            "trust_chain/derive.rs",
            "trust_chain/witness.rs",
            "trust_retirement/transfer.rs"
        ]
    );
}

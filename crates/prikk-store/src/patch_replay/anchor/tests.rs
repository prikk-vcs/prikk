//! RFC 136 increment 2a: who may anchor.

use std::path::{Path, PathBuf};

/// Only read-only reports may name `Anchoring::ReadOnlyReport` (§10.3c ruling 1). Every worktree write
/// and rollback preview goes through `replay_supported_patch_chain`, which passes `Anchoring::Never`. A
/// new file naming the anchored purpose fails here, naming the file, until it is judged a read-only
/// report and added to the list.
#[test]
fn every_read_only_anchor_caller_is_a_read_only_report() {
    const ALLOWED: &[&str] = &[
        "patch_replay.rs",
        "bundle/preview.rs",
        "patch_replay/anchor.rs",
        // 0.66.0 Series 3 (R): `cat` and `tree` read a point lazily, a read-only report like the others.
        "patch_replay/lazy_point.rs",
    ];
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![src.clone()];
    let mut callers: Vec<PathBuf> = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs")
                || crate::test_gates::source_classification::is_test_source(
                    path.strip_prefix(&src).unwrap_or(&path),
                )
            {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let names_it = text.lines().any(|line| {
                let trimmed = line.trim_start();
                !trimmed.starts_with("//") && line.contains("Anchoring::ReadOnlyReport")
            });
            if names_it {
                callers.push(path.strip_prefix(&src).unwrap_or(&path).to_path_buf());
            }
        }
    }
    let unexpected: Vec<String> = callers
        .iter()
        .filter(|path| {
            !ALLOWED
                .iter()
                .any(|allowed| Path::new(allowed) == path.as_path())
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(
        unexpected.is_empty(),
        "these files name Anchoring::ReadOnlyReport but are not read-only reports: {unexpected:?}"
    );
    for required in ["patch_replay.rs", "bundle/preview.rs"] {
        assert!(
            callers.iter().any(|path| path == Path::new(required)),
            "fixture sanity: {required} anchors its read-only report"
        );
    }
}

/// RFC 136 increment 2b §2: only `patch_replay.rs` names `Anchoring::VerifiedWorktreeWrite`, and only
/// the worktree writes (`patch_checkout.rs`, `branch_switch.rs`) call its entry point. A new file using
/// either fails here, naming the file.
#[test]
fn only_worktree_writes_use_the_verified_anchor() {
    // Paths, never rendered strings: `Path` compares by component, so `Path::new("a/b.rs")` equals the
    // `a\b.rs` this walk yields on Windows, while the `display()` string it used to build did not --
    // which is what made this test the Windows suite's second failure (DC-87).
    fn files_naming(needle: &str) -> Vec<PathBuf> {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src.clone()];
        let mut found = Vec::new();
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                if path.extension().and_then(|e| e.to_str()) != Some("rs")
                    || name == "tests.rs"
                    || path.components().any(|c| c.as_os_str() == "tests")
                {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if text
                    .lines()
                    .any(|line| !line.trim_start().starts_with("//") && line.contains(needle))
                {
                    found.push(path.strip_prefix(&src).unwrap_or(&path).to_path_buf());
                }
            }
        }
        found.sort();
        found
    }
    assert_eq!(
        files_naming("Anchoring::VerifiedWorktreeWrite"),
        // Component order, not byte order: `Path`'s `Ord` compares components, so the directory entry
        // sorts before the file whose stem it shares -- the same on every platform.
        [
            Path::new("patch_replay/anchor.rs"),
            Path::new("patch_replay.rs")
        ],
        "files naming the verified worktree-write anchor"
    );
    assert_eq!(
        files_naming("replay_for_verified_worktree_write("),
        [
            Path::new("branch_switch.rs"),
            Path::new("patch_checkout.rs"),
            Path::new("patch_replay.rs"),
            // 0.56.0 step W3b: `materialize_after_publish` (step 4 of R3's own ruling) is the
            // shared materialization every current-branch-moving producer calls after its own
            // publish -- the identical function `branch_switch.rs`'s own ordinary path already
            // uses, not a second, parallel anchor-trust decision.
            Path::new("worktree_materialize.rs")
        ],
        "callers of the verified worktree-write replay"
    );
}

/// The mirror control for `extract`'s own site (0.54.0 step 3 Part 2): only `patch_replay/anchor.rs`
/// names `Anchoring::VerifiedExtract` in production source -- `patch_replay::extract`'s own
/// `search_admitted_anchor` is a parallel, independent implementation of the identical trust walk
/// (never holding file content resident, module doc), cross-checked against this shared mechanism
/// by `patch_replay/extract/tests.rs`'s own trust-rule test rather than calling into it. A new file
/// naming the variant fails here, naming the file -- the same shape
/// `only_worktree_writes_use_the_verified_anchor` already gives `VerifiedWorktreeWrite`, so each
/// site's own control stays independent (`anchor_trust.rs`'s own top-of-file doc).
#[test]
fn only_anchor_rs_names_the_extract_verified_anchor_in_production_source() {
    fn files_naming(needle: &str) -> Vec<PathBuf> {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src.clone()];
        let mut found = Vec::new();
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                if path.extension().and_then(|e| e.to_str()) != Some("rs")
                    || name == "tests.rs"
                    || path.components().any(|c| c.as_os_str() == "tests")
                {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if text
                    .lines()
                    .any(|line| !line.trim_start().starts_with("//") && line.contains(needle))
                {
                    found.push(path.strip_prefix(&src).unwrap_or(&path).to_path_buf());
                }
            }
        }
        found.sort();
        found
    }
    assert_eq!(
        files_naming("Anchoring::VerifiedExtract"),
        [Path::new("patch_replay/anchor.rs")],
        "only the shared anchoring module may name extract's own verified-anchor variant in \
         production source"
    );
}

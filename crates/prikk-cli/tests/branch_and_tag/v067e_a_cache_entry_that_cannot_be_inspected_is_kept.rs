//! 0.67.0 fix round 1 F2 (C1): **`doctor --rebuild-caches` never removes what it could not inspect.** Through `cc07af74` an entry at the
//! trusted-history cache's path whose kind could not be read was taken for a file, and a file that could not be read for a damaged one:
//! `--rebuild-caches` then removed it. Now either is refused in words (what could not be inspected, and that nothing was removed), exit `1`, the
//! entry kept; `doctor`'s note says the same.
//!
//! Made unreadable by permissions (Unix only; a run as root reads through them, and the test says so and stops). **Red control** (the report): the
//! old arms restored, and both cases go red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::v065s3_branch_reopen::{one, seeded};

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn said(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `doctor`, `--rebuild-caches --plan-only` and `--rebuild-caches` over the cache made unreadable by `lock`, undone by `unlock`.
fn refused_and_kept(tag: &str, lock: impl Fn(&Path), unlock: impl Fn(&Path), why: &str) {
    let repo = seeded(tag);
    let cache = repo.join(".prikk/cache/trusted-history.v1");
    let kept = std::fs::read(&cache).expect("the seal kept a judgement");
    lock(&repo);
    if std::fs::read(&cache).is_ok() {
        unlock(&repo);
        eprintln!(
            "{tag}: the permissions do not stop this process's reads (run as root?): not measured"
        );
        let _ = std::fs::remove_dir_all(&repo);
        return;
    }
    let doctor = said(&one(&repo, &["doctor"]));
    assert!(
        doctor.contains("(.prikk/cache/trusted-history.v1) could not be inspected (")
            && doctor.contains(why)
            && doctor.contains("so `prikk doctor --rebuild-caches` refuses it and removes nothing"),
        "{doctor}"
    );
    for args in [
        &["doctor", "--rebuild-caches", "--plan-only"][..],
        &["doctor", "--rebuild-caches"],
    ] {
        let out = one(&repo, args);
        let text = said(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {text}");
        assert!(
            text.contains(".prikk/cache/trusted-history.v1 could not be inspected (")
                && text.contains(why)
                && text.contains("nothing was removed or written"),
            "{args:?}: {text}"
        );
    }
    unlock(&repo);
    assert_eq!(
        std::fs::read(&cache).expect("the entry is kept"),
        kept,
        "kept byte for byte"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_cache_file_that_cannot_be_read_is_refused_and_kept() {
    refused_and_kept(
        "v067e-file",
        |repo| set_mode(&repo.join(".prikk/cache/trusted-history.v1"), 0o000),
        |repo| set_mode(&repo.join(".prikk/cache/trusted-history.v1"), 0o644),
        "it could not be read: ",
    );
}

#[test]
fn a_cache_entry_whose_kind_cannot_be_read_is_refused_and_kept() {
    refused_and_kept(
        "v067e-kind",
        |repo| set_mode(&repo.join(".prikk/cache"), 0o000),
        |repo| set_mode(&repo.join(".prikk/cache"), 0o755),
        "its kind could not be read: ",
    );
}

//! 0.68.0 Series 3 W2 (external 084 §2.4): **a failed write to the cache names the file.** Over a `.prikk/cache` this user could not write, `doctor --rebuild-caches` and `commit`
//! said `error: i/o error: Permission denied (os error 13)` and nothing of where. The atomic write (`write_file_atomically`) now says `<path>: <error>` for an error the operating
//! system gave, the form `create_new_file_required` already used.
//!
//! **This file's check is Unix only, and says so:** it is the case 084 measured (a cache directory at mode 555), and Windows has no mode bits that refuse a new file in a
//! directory. The same cause on every platform is `foundation::fsutil::tests::an_atomic_write_the_system_refuses_names_the_file` (the destination is a directory).
//!
//! **Red control** (the report): the `naming_the_file` calls taken out: both fail, and this one prints the old bare sentence.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Output;

#[cfg(unix)]
use crate::support;

#[cfg(unix)]
fn the_repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    repo
}

#[cfg(unix)]
fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// What the write must say: the file it was writing (a name, never a separator: the path's form is the platform's), and not the bare sentence.
#[cfg(unix)]
fn assert_names_the_file(output: &Output, what: &str) {
    assert_eq!(output.status.code(), Some(1), "{what}: {}", said(output));
    let said = said(output);
    assert!(
        said.contains("commit-index.v2"),
        "{what} must name the file it could not write: {said}"
    );
    assert!(
        !said
            .trim_end()
            .ends_with("error: i/o error: Permission denied (os error 13)"),
        "{what} said the bare sentence: {said}"
    );
}

/// **Unix only, and said so here:** a directory that refuses a new file by its mode is a Unix thing (084 §2.4 measured mode 555). Root creates files whatever the mode, so the
/// refusal could not be seen: the test says so and stops, as `h2c_seed_out_needs_its_directory` does.
#[cfg(unix)]
#[test]
fn an_unwritable_cache_directory_names_the_file_for_commit_and_doctor() {
    use std::os::unix::fs::PermissionsExt;
    let repo = the_repository("s3w2-cache-ro");
    let cache = repo.join(".prikk").join("cache");
    let before = std::fs::metadata(&cache).unwrap().permissions().mode();
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o555)).unwrap();
    let probe = cache.join("probe");
    if std::fs::write(&probe, b"x").is_ok() {
        let _ = std::fs::remove_file(&probe);
        std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(before)).unwrap();
        eprintln!("skipped: this process can create files in a mode 555 directory (it is root)");
        let _ = std::fs::remove_dir_all(&repo);
        return;
    }
    let doctor = support::prikk(&repo)
        .args(["doctor", "--rebuild-caches"])
        .output()
        .unwrap();
    std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
    let committed = support::commit(&repo, "heads/main", "two");
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(before)).unwrap();
    assert_names_the_file(&doctor, "doctor --rebuild-caches");
    assert_names_the_file(&committed, "commit");
    assert!(
        said(&committed).contains("Permission denied"),
        "the system's words stay: {}",
        said(&committed)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

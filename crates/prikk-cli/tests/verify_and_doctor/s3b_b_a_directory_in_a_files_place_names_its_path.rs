//! 0.68.0 Series 3b B (review of Series 3, finding 2): **an error about a path names the path.** `commit` over a directory at `.prikk/cache/commit-index.v2` said only
//! `error: integrity error: read target is not a regular file`. It says the whole path first now, in the form W2 (2) used (`<path>: <error>`).
//!
//! **This check runs on every OS:** a directory in a file's place needs no mode bits. The sentence differs by platform (Windows' own reader names the path in its own words and
//! has always done so); what holds everywhere is that the file is named and the bare sentence is gone. On Unix the whole path and the form are asserted.
//!
//! **Red control** (the report): the naming taken out of the read site: this test prints the old bare sentence.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;

#[test]
fn commit_over_a_directory_at_the_commit_index_names_the_path() {
    let repo = support::unique_repo("s3b-b-dir-in-a-files-place");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    let index = repo.join(".prikk").join("cache").join("commit-index.v2");
    assert!(
        index.is_file(),
        "a commit made the index: {}",
        index.display()
    );
    std::fs::remove_file(&index).unwrap();
    std::fs::create_dir(&index).unwrap();
    std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
    let output = support::commit(&repo, "heads/main", "two");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("commit-index.v2"),
        "the refusal must name the file: {said}"
    );
    assert!(
        !said.contains("integrity error: read target is not a regular file"),
        "the bare sentence is gone: {said}"
    );
    #[cfg(unix)]
    assert!(
        said.contains(&format!(
            "{}: read target is not a regular file",
            index.display()
        )),
        "`<whole path>: <error>`: {said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

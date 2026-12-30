// SPDX-License-Identifier: Apache-2.0
//! 0.73.0 step 1, part 6: **`commit` says when a file is too large to be shared or backed up.** A file whose object is over the per-object bound (256 MiB) was committed and sealed without a word, and then the branch
//! could never be bundled nor the repository archived. Now one note follows `commit`'s output: it names each file and its size, says what will not work once the file is sealed, and gives the way out. The exit
//! code is unchanged and nothing is refused. **One function decides** for the note, the bundle and the archive: a file of the bound less the 69 bytes of the object's header travels, one more byte does not.
//!
//! The bound is lowered for the binary under test (`PRIKK_TEST_OBJECT_BOUND`, `test-support` builds): 4,096, so a file of **4,027** bytes travels and one of **4,028** does not.
//!
//! **Controls:** both sizes, text and binary; the printed lines typed as they stand, then `commit`, `seal`, `bundle export` and `archive export` pass; an edit of a file sealed over the bound prints nothing; a file already
//! in the project that is edited over the bound gets its own way out (`.prikkignore` does not hide a file that is tracked). **Perturb:** the note judged by another size than the bundle's (the header left out)
//! fails the two-sizes test; the note given where the version before was over the bound fails the edit test.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

const BOUND: &str = "4096";
/// The largest file whose object is within [`BOUND`]: the bound less the 69 bytes of the object's header.
const TRAVELS: usize = 4096 - 69;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn bounded(repo: &Path) -> std::process::Command {
    let mut command = support::prikk(repo);
    command.env("PRIKK_TEST_OBJECT_BOUND", BOUND);
    command
}

fn run(repo: &Path, args: &[&str]) -> Output {
    bounded(repo).args(args).output().unwrap()
}

fn commit(repo: &Path, message: &str) -> Output {
    bounded(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(["commit", "--ref", "heads/main", "-m", message])
        .output()
        .unwrap()
}

fn seal(repo: &Path) -> Output {
    support::trust_maintainer(repo);
    bounded(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap()
}

fn fresh(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

fn put(repo: &Path, name: &str, len: usize, fill: u8) {
    std::fs::write(repo.join(name), vec![fill; len]).unwrap();
}

/// A binary file of `len` bytes (a byte that is not UTF-8 makes it binary).
fn put_binary(repo: &Path, name: &str, len: usize, fill: u8) {
    let mut bytes = vec![fill; len];
    bytes[0] = 0xff;
    std::fs::write(repo.join(name), bytes).unwrap();
}

fn noted(output: &Output) -> bool {
    text(output).lines().any(|line| line.starts_with("note: "))
}

/// The lines of the way out, as printed (the ones indented by two spaces after the `to leave it out` line).
fn way_out(output: &Output) -> Vec<String> {
    let said = text(output);
    let mut lines = said
        .lines()
        .skip_while(|l| !l.starts_with("to leave it out"));
    lines.next();
    lines
        .take_while(|l| l.starts_with("  "))
        .map(|l| l.trim().to_string())
        .collect()
}

/// Run a printed line the way it was typed: through a shell, in the repository, with the same environment as `prikk`.
fn type_it(repo: &Path, line: &str) -> Output {
    if let Some(rest) = line.strip_prefix("prikk ") {
        let args: Vec<&str> = rest.split(' ').collect();
        return run(repo, &args);
    }
    std::process::Command::new("sh")
        .arg("-c")
        .arg(line)
        .current_dir(repo)
        .output()
        .unwrap()
}

#[test]
fn a_text_file_of_the_bound_less_the_header_gets_no_note_and_one_more_byte_gets_one() {
    let repo = fresh("part6-two-sizes-text");
    put(&repo, "fits.txt", TRAVELS, b'a');
    let said = commit(&repo, "fits");
    support::ok(&said, "commit of a file of 4,027 bytes");
    assert!(
        !noted(&said),
        "a file that travels gets no note: {}",
        text(&said)
    );
    support::ok(&seal(&repo), "seal");
    let bundle = repo.join("fits.bundle");
    support::ok(
        &run(
            &repo,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export of a file that travels",
    );
    support::ok(
        &run(
            &repo,
            &[
                "archive",
                "export",
                repo.join("fits.prepo").to_str().unwrap(),
            ],
        ),
        "archive export of a file that travels",
    );

    put(&repo, "over.txt", TRAVELS + 1, b'b');
    let said = commit(&repo, "over");
    support::ok(&said, "commit still exits 0 with the note");
    assert!(noted(&said), "one byte more gets the note: {}", text(&said));
    assert!(
        text(&said).contains(&format!("over.txt: {} bytes", TRAVELS + 1)),
        "the note names the file and its size: {}",
        text(&said)
    );
    assert!(
        text(&said).contains("4096 bytes") && text(&said).contains("4027 bytes at most"),
        "the note names the bound and the largest file: {}",
        text(&said)
    );
    // The same size is what the bundle refuses (one function decides): sealed, the branch cannot be bundled.
    support::ok(
        &seal(&repo),
        "seal (a file over the bound is sealed all the same)",
    );
    let refused = run(
        &repo,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            repo.join("over.bundle").to_str().unwrap(),
        ],
    );
    assert!(
        !refused.status.success(),
        "the bundle refuses what the note spoke of"
    );
    assert!(
        text(&refused).contains("per-object bound"),
        "{}",
        text(&refused)
    );
}

#[test]
fn a_binary_file_of_the_bound_less_the_header_gets_no_note_and_one_more_byte_gets_one() {
    let repo = fresh("part6-two-sizes-binary");
    put_binary(&repo, "fits.bin", TRAVELS, 7);
    let said = commit(&repo, "fits");
    support::ok(&said, "commit");
    assert!(!noted(&said), "{}", text(&said));
    put_binary(&repo, "over.bin", TRAVELS + 1, 7);
    let said = commit(&repo, "over");
    support::ok(&said, "commit");
    assert!(noted(&said), "{}", text(&said));
    assert!(
        text(&said).contains(&format!("over.bin: {} bytes", TRAVELS + 1)),
        "{}",
        text(&said)
    );
}

#[test]
fn the_way_out_typed_as_printed_leaves_a_repository_that_commits_seals_bundles_and_archives() {
    let repo = fresh("part6-way-out");
    put(&repo, "small.txt", 10, b's');
    put_binary(&repo, "my big.bin", TRAVELS + 500, 9);
    let said = commit(&repo, "both");
    support::ok(&said, "commit");
    assert!(noted(&said), "{}", text(&said));
    let lines = way_out(&said);
    assert_eq!(
        lines.len(),
        2,
        "uncommit, then the path in .prikkignore: {lines:?}"
    );
    assert!(lines[0].starts_with("prikk uncommit "), "{lines:?}");
    assert!(
        lines[1].contains(".prikkignore") && lines[1].contains("'my big.bin'"),
        "{lines:?}"
    );

    for line in &lines {
        support::ok(&type_it(&repo, line), line);
    }
    // The file is out of the way: the next commit takes the small file in, says nothing, and everything passes.
    let said = commit(&repo, "again");
    support::ok(&said, "commit after the way out");
    assert!(!noted(&said), "{}", text(&said));
    support::ok(&seal(&repo), "seal after the way out");
    support::ok(
        &run(
            &repo,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                repo.join("ok.bundle").to_str().unwrap(),
            ],
        ),
        "bundle export after the way out",
    );
    support::ok(
        &run(
            &repo,
            &["archive", "export", repo.join("ok.prepo").to_str().unwrap()],
        ),
        "archive export after the way out",
    );
}

#[test]
fn uncommit_alone_is_a_circle_and_the_note_comes_again() {
    let repo = fresh("part6-circle");
    put(&repo, "big.txt", TRAVELS + 10, b'c');
    let said = commit(&repo, "big");
    let lines = way_out(&said);
    support::ok(&type_it(&repo, &lines[0]), "uncommit");
    let said = commit(&repo, "big again");
    assert!(
        noted(&said),
        "the next commit takes the file in again, and says so: {}",
        text(&said)
    );
}

#[test]
fn an_edit_of_a_file_sealed_over_the_bound_prints_nothing() {
    let repo = fresh("part6-edit-of-over");
    put(&repo, "big.txt", TRAVELS + 10, b'c');
    put_binary(&repo, "big.bin", TRAVELS + 10, 3);
    put(&repo, "small.txt", 10, b's');
    assert!(noted(&commit(&repo, "over")), "the first commit says so");
    support::ok(&seal(&repo), "seal");

    // A text edit that is small, and a binary file replaced by another over the bound: the version before was over it already.
    std::fs::write(
        repo.join("big.txt"),
        [vec![b'c'; TRAVELS + 10], b"more\n".to_vec()].concat(),
    )
    .unwrap();
    put_binary(&repo, "big.bin", TRAVELS + 200, 4);
    let said = commit(&repo, "edit");
    support::ok(&said, "commit");
    assert!(!noted(&said), "nothing new to say: {}", text(&said));
    // A whole new content of a text file over the bound, replacing a text over the bound: the same. A small file edited in the same commit is not named for it: the patch is over the bound
    // by the edit of the version that was over it already, and without that edit it travels.
    put(&repo, "big.txt", TRAVELS + 3000, b'd');
    put(&repo, "small.txt", 15, b't');
    let said = commit(&repo, "rewrite");
    support::ok(&said, "commit");
    assert!(!noted(&said), "{}", text(&said));
}

#[test]
fn a_file_in_the_project_that_grows_over_the_bound_gets_its_own_way_out() {
    let repo = fresh("part6-edited");
    put(&repo, "was-small.txt", 10, b'a');
    put_binary(&repo, "was-small.bin", 10, 5);
    support::ok(&commit(&repo, "small"), "commit");
    support::ok(&seal(&repo), "seal");

    put(&repo, "was-small.txt", 9000, b'z');
    put_binary(&repo, "was-small.bin", TRAVELS + 1, 6);
    let said = commit(&repo, "grown");
    support::ok(&said, "commit");
    let shown = text(&said);
    assert!(noted(&said), "{shown}");
    assert!(
        shown.contains("was-small.txt: 9000 bytes of text in one edit"),
        "{shown}"
    );
    assert!(
        shown.contains(&format!("was-small.bin: {} bytes", TRAVELS + 1)),
        "{shown}"
    );
    assert!(
        shown
            .contains("is in the project already, and `.prikkignore` does not hide a file that is"),
        "{shown}"
    );
    let lines = way_out(&said);
    assert_eq!(
        lines.len(),
        1,
        "only `uncommit` is a command here: {lines:?}"
    );
    assert!(
        !shown.contains(">> .prikkignore"),
        "no line that would not work: {shown}"
    );
    // What it says works: uncommit, make the files smaller, commit, seal, bundle, archive.
    support::ok(&type_it(&repo, &lines[0]), "uncommit");
    assert!(
        shown.contains("change less of it in one commit")
            && shown.contains("make it at most 4027 bytes"),
        "a text edit is told to change less, a binary file a size: {shown}"
    );
    put(&repo, "was-small.txt", 2000, b'z');
    put_binary(&repo, "was-small.bin", 4027, 6);
    let said = commit(&repo, "smaller");
    support::ok(&said, "commit");
    assert!(!noted(&said), "{}", text(&said));
    support::ok(&seal(&repo), "seal");
    support::ok(
        &run(
            &repo,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                repo.join("ok.bundle").to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
}

#[test]
fn several_files_are_named_in_one_note() {
    let repo = fresh("part6-several");
    put(&repo, "a.txt", TRAVELS + 1, b'a');
    put(&repo, "b.txt", TRAVELS + 2, b'b');
    let said = commit(&repo, "two");
    let shown = text(&said);
    assert_eq!(
        shown.lines().filter(|l| l.starts_with("note: ")).count(),
        1,
        "one note: {shown}"
    );
    assert!(shown.contains("these 2 files are too large"), "{shown}");
    assert!(
        shown.contains(&format!("a.txt: {} bytes", TRAVELS + 1)),
        "{shown}"
    );
    assert!(
        shown.contains(&format!("b.txt: {} bytes", TRAVELS + 2)),
        "{shown}"
    );
    assert_eq!(
        way_out(&said).len(),
        3,
        "one uncommit, one line for each path: {shown}"
    );
}

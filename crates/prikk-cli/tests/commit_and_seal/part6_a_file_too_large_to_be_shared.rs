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

/// The way out, as printed: the command (`prikk uncommit ...`), then each path of the lines the note says to add to `.prikkignore` (the lines of the note that name a path that cannot be a line are not among them).
fn way_out(output: &Output) -> Vec<String> {
    let said = text(output);
    let mut lines = said
        .lines()
        .skip_while(|l| !l.starts_with("to leave it out"));
    lines.next();
    let mut out = vec![lines.next().unwrap_or_default().trim().to_string()];
    if lines.next().is_some_and(|l| l.starts_with("then add ")) {
        out.extend(
            lines
                .take_while(|l| {
                    *l != "(or move the file out of the project)"
                        && !l.contains("cannot be written as a line of `.prikkignore`")
                })
                .map(str::to_string),
        );
    }
    out
}

/// Run a printed command the way it was typed: in the repository, with the same environment as `prikk`.
fn type_it(repo: &Path, line: &str) -> Output {
    let rest = line.strip_prefix("prikk ").expect("a prikk command");
    let args: Vec<&str> = rest.split(' ').collect();
    run(repo, &args)
}

/// What a person does when told *add this line to `.prikkignore`*: a line of its own at the end, whether or not the last line had a line break.
fn add_line(repo: &Path, line: &str) {
    let file = repo.join(".prikkignore");
    let mut bytes = std::fs::read(&file).unwrap_or_default();
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(line.as_bytes());
    bytes.push(b'\n');
    std::fs::write(&file, bytes).unwrap();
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
        "uncommit, then the path as a line of .prikkignore: {lines:?}"
    );
    assert!(lines[0].starts_with("prikk uncommit "), "{lines:?}");
    assert_eq!(
        lines[1], "my big.bin",
        "the path alone, as .prikkignore reads it, with no quoting: {lines:?}"
    );
    assert!(
        !text(&said).contains("echo") && !text(&said).contains(">>"),
        "no shell line: {}",
        text(&said)
    );

    support::ok(&type_it(&repo, &lines[0]), &lines[0]);
    add_line(&repo, &lines[1]);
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
        !shown.contains("then add ") && !shown.contains(".prikkignore`:"),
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

/// The files of the repository as `extract` writes them (the worktree is not asked: what a commit took in is).
fn extracted(repo: &Path, name: &str) -> Vec<String> {
    let out =
        std::env::temp_dir().join(format!("part6-extract-{name}-{}", support::unique_suffix()));
    support::ok(
        &run(
            repo,
            &["extract", "--ref", "heads/main", out.to_str().unwrap()],
        ),
        "extract",
    );
    let mut files = Vec::new();
    let mut stack = vec![out.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push(
                    path.strip_prefix(&out)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    files.sort();
    files
}

/// Round 3 (architect review v1 §3.1): the note said `echo big.bin >> .prikkignore`, which, typed as printed over a `.prikkignore` whose last line has no line break, wrote `buildbig.bin` and
/// lost **both** rules: the next commit took in the big file and `build/junk.o`. The note now says *add this line* and gives the path alone. **Control:** a `.prikkignore` with a final line
/// break, with none, and none at all; names with a space, a quote and a directory: the line is added as a person adds it, and the next `commit` takes in neither the file nor what a rule hid before.
#[test]
fn the_line_the_note_says_to_add_keeps_every_rule_and_hides_the_file() {
    for (case, before) in [
        ("with-newline", Some("build\n")),
        ("without-newline", Some("build")),
        ("absent", None),
    ] {
        // The names Windows can hold run everywhere. A double quote cannot be part of a name there (OS error 123, *InvalidFilename*), so that name runs on Unix only.
        let names = ["big.bin", "my big.bin", "it's.bin", "sub/dir/big file.bin"]
            .into_iter()
            .chain(cfg!(unix).then_some("say \"hi\".bin"));
        for (index, name) in names.enumerate() {
            let repo = fresh(&format!("part6-line-{case}-{index}"));
            if let Some(before) = before {
                std::fs::write(repo.join(".prikkignore"), before).unwrap();
            }
            std::fs::create_dir_all(repo.join("build")).unwrap();
            put(&repo, "build/junk.o", 10, b'j');
            put(&repo, "small.txt", 10, b's');
            std::fs::create_dir_all(repo.join(name).parent().unwrap()).unwrap();
            put_binary(&repo, name, TRAVELS + 500, 9);
            let said = commit(&repo, "big");
            support::ok(&said, "commit");
            let lines = way_out(&said);
            assert_eq!(lines.len(), 2, "{case} {name}: {lines:?}\n{}", text(&said));
            assert_eq!(lines[1], name, "{case}: the path alone: {}", text(&said));
            support::ok(&type_it(&repo, &lines[0]), "uncommit");
            add_line(&repo, &lines[1]);
            let again = commit(&repo, "again");
            support::ok(&again, "commit after the line");
            assert!(!noted(&again), "{case} {name}: {}", text(&again));
            support::ok(&seal(&repo), "seal");
            let files = extracted(&repo, "one");
            assert!(
                !files.iter().any(|f| f == name),
                "{case} {name}: the big file is not taken in: {files:?}"
            );
            assert!(
                before.is_none() || !files.iter().any(|f| f == "build/junk.o"),
                "{case} {name}: the rule that was there still hides build/: {files:?}"
            );
            assert!(
                files.iter().any(|f| f == "small.txt") && files.iter().any(|f| f == ".prikkignore"),
                "{case} {name}: {files:?}"
            );
        }
    }
}

/// A name that cannot be one line of `.prikkignore` (the line is read without the spaces around it) gets **no line**: the note names the move out of the project, and that works.
#[test]
fn a_name_that_cannot_be_a_line_of_the_ignore_file_is_told_to_leave_the_project() {
    let repo = fresh("part6-no-line");
    put(&repo, "small.txt", 10, b's');
    put_binary(&repo, " lead.bin", TRAVELS + 500, 9);
    let said = commit(&repo, "big");
    support::ok(&said, "commit");
    let shown = text(&said);
    assert!(noted(&said), "{shown}");
    assert!(
        shown.contains(" lead.bin cannot be written as a line of `.prikkignore`")
            && !shown.contains("then add "),
        "no line for it, and the move out of the project instead: {shown}"
    );
    let lines = way_out(&said);
    assert_eq!(lines.len(), 1, "only `uncommit`: {lines:?}");
    support::ok(&type_it(&repo, &lines[0]), "uncommit");
    std::fs::remove_file(repo.join(" lead.bin")).unwrap();
    let again = commit(&repo, "again");
    support::ok(&again, "commit after moving it out");
    assert!(!noted(&again), "{}", text(&again));
}

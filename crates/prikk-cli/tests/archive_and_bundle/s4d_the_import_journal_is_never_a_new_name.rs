//! 0.70.0 Series 4, Part 4d: **the archive import's journal is never a new name** (`platform-support.md`, residual (d); `archive/import.rs`, `write_journal`).
//!
//! Windows cannot make a new name durable. The import used to remove the empty journal the last import left and create a new file, so **every** import depended on a new name. `init` creates
//! `.prikk/import/journal` empty now (with the other files it makes, before `FORMAT`), an older repository gets it at its first write command, and the import writes into the file that is there.
//!
//! | state | `read_journal` | the same import again | `doctor` | `--cancel-import` | way on | held by |
//! |---|---|---|---|---|---|---|
//! | absent (a repository an older prikk made) | none | works: the file is created empty first | says nothing | refuses: *no archive import journal is present* | the import, or any write command | [`a_repository_an_older_prikk_made_gets_the_journal_at_its_first_write_command`], [`an_import_works_in_a_repository_without_the_journal`] |
//! | empty (`init`'s, or after an import) | none | works, **into the same file** | says nothing | refuses, as absent | the import | [`init_leaves_the_empty_import_journal`], [`the_journal_file_is_the_same_file_through_every_kind_of_run`] |
//! | whole (an import killed after the journal) | the journal | resumes | names the import and its id | cuts the import back, **empties the file** (keeps it) | the same import, or the cancel | [`the_journal_file_is_the_same_file_through_every_kind_of_run`] (the cancel), `s4b_a_lost_import_journal_creation` |
//! | torn (a write cut short: a prefix of a journal) | refuses: *too short* or *failed its own checksum* | refuses the same | names the id; *could not be read* | refuses the same | **none today**: see `platform-support.md` (d) | no test makes it read as anything else (it cannot be told from damage) |
//! | a second import at the same time | | refused by the locks the first holds | | | the first import's end | [`a_second_import_while_one_runs_is_refused_and_leaves_the_first_journal_as_it_was`] |
//!
//! **The first two tests run on every platform** (nothing in them needs `cfg(unix)`); the rest use a kill or a file identity, which the platform gives on Unix.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

pub(super) fn journal(repo: &Path) -> PathBuf {
    repo.join(".prikk/import/journal")
}

pub(super) fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

pub(super) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

pub(super) fn verify_is_zero(repo: &Path, what: &str) {
    let verified = support::verify(repo);
    assert_eq!(
        verified.status.code(),
        Some(0),
        "{what}: {}",
        text(&verified)
    );
}

pub(super) fn an_archive_of_a_sender(tag: &str) -> PathBuf {
    let source = support::unique_repo(tag);
    support::init(&source);
    for (path, body) in [("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n")] {
        support::generation(&source, "heads/main", path, body.as_bytes(), path);
    }
    let archive = std::env::temp_dir().join(format!("{tag}-{}.prepo", support::unique_suffix()));
    support::ok(
        &run(&source, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    let _ = std::fs::remove_dir_all(source);
    archive
}

pub(super) fn a_receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

/// **`init` leaves the empty journal**, at every format `init` writes, and the repository verifies. **Red control:** the CLI's own first write (the baseline `prikk init` records) creates the file too, so this
/// test is red only with the creation gone from `ensure_write_state` as well; the store test `init_makes_the_import_journal_empty_at_every_format…` is the one red on `init`'s list alone.
#[test]
fn init_leaves_the_empty_import_journal() {
    for format in [None, Some("8"), Some("9"), Some("10")] {
        let repo = support::unique_repo("s4d-init");
        let mut args = vec!["init"];
        if let Some(number) = format {
            args.extend(["--repository-format", number]);
        }
        support::ok(&run(&repo, &args), "init");
        let metadata = std::fs::metadata(journal(&repo))
            .unwrap_or_else(|error| panic!("init (format {format:?}) left no journal: {error}"));
        assert!(metadata.is_file(), "a regular file");
        assert_eq!(metadata.len(), 0, "empty: no import in progress");
        verify_is_zero(&repo, "after init");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **An interrupted `init` still completes on a re-run**, whether the kill came before the journal was made or after it. The state a kill before the marker leaves is `init`'s entries and no
/// marker (`v062s1p2_init_k_rows`); here the journal is gone from it (a kill before the journal) or still there (after it). **Red control:** the journal in `init`'s creation but not in its
/// list of what a killed `init` leaves refuses the second case as populated; out of both, the first leaves none.
#[test]
fn an_interrupted_init_still_completes_on_a_rerun() {
    for (history, journal_survives) in [
        ("a kill before the journal", false),
        ("a kill after the journal", true),
    ] {
        let repo = support::unique_repo("s4d-killed-init");
        support::ok(&run(&repo, &["init"]), "init");
        std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
        std::fs::remove_file(repo.join(".prikk/worktree.baseline")).unwrap();
        if !journal_survives {
            std::fs::remove_dir_all(repo.join(".prikk/import")).unwrap();
        }
        let refused = run(&repo, &["verify"]);
        assert_eq!(
            refused.status.code(),
            Some(1),
            "{history}: {}",
            text(&refused)
        );
        assert!(
            text(&refused).contains("an `init` did not finish here"),
            "{history}: {}",
            text(&refused)
        );
        support::ok(
            &run(&repo, &["init"]),
            &format!("init again after {history}"),
        );
        let metadata = std::fs::metadata(journal(&repo))
            .unwrap_or_else(|error| panic!("{history}: the re-run left no journal: {error}"));
        assert_eq!(metadata.len(), 0, "{history}");
        verify_is_zero(&repo, history);
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **A repository an older prikk made** (0.69.0's `init` left no `import/`): a read creates nothing, the first write command creates the journal, empty, and then an import works.
/// **Red control:** `ensure_write_state` without the journal leaves the repository as it was after the write command.
#[test]
fn a_repository_an_older_prikk_made_gets_the_journal_at_its_first_write_command() {
    let repo = a_receiver("s4d-older");
    std::fs::remove_dir_all(repo.join(".prikk/import")).unwrap();
    verify_is_zero(&repo, "the older shape");
    assert!(!journal(&repo).exists(), "a reader creates nothing");
    support::ok(&run(&repo, &["status"]), "status");
    assert!(!journal(&repo).exists(), "a reader creates nothing");
    std::fs::write(repo.join("n.txt"), b"n\n").unwrap();
    support::ok(
        &support::commit(&repo, "heads/main", "n"),
        "the first write command",
    );
    let metadata =
        std::fs::metadata(journal(&repo)).expect("the first write command created the journal");
    assert_eq!(metadata.len(), 0);
    verify_is_zero(&repo, "after the first write command");

    // And an import of an archive works in it.
    let archive = an_archive_of_a_sender("s4d-older-sender");
    let imported = run(&repo, &["archive", "import", archive.to_str().unwrap()]);
    support::ok(&imported, "import");
    assert_eq!(std::fs::metadata(journal(&repo)).unwrap().len(), 0);
    verify_is_zero(&repo, "after the import");
    let _ = std::fs::remove_file(archive);
    let _ = std::fs::remove_dir_all(repo);
}

/// **The import is the first write command of an older repository**: the journal is absent when it starts. It works, lands the branch, and leaves the journal empty.
/// **Red control:** `write_journal` without the creation (an append to a file that is not there) is a refusal.
#[test]
fn an_import_works_in_a_repository_without_the_journal() {
    let repo = a_receiver("s4d-absent");
    std::fs::remove_dir_all(repo.join(".prikk/import")).unwrap();
    let archive = an_archive_of_a_sender("s4d-absent-sender");
    let imported = run(&repo, &["archive", "import", archive.to_str().unwrap()]);
    support::ok(&imported, "import into a repository without the journal");
    assert_eq!(
        std::fs::metadata(journal(&repo))
            .expect("the import left the journal")
            .len(),
        0
    );
    let branches = run(&repo, &["branch"]);
    assert!(
        text(&branches).contains("remotes/heads/main"),
        "the branch landed: {}",
        text(&branches)
    );
    verify_is_zero(&repo, "after the import");
    let doctor = run(&repo, &["doctor"]);
    assert!(!text(&doctor).contains("INTERRUPTED"), "{}", text(&doctor));
    let _ = std::fs::remove_file(archive);
    let _ = std::fs::remove_dir_all(repo);
}

#[cfg(unix)]
pub(super) fn identity(repo: &Path) -> u64 {
    std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(journal(repo)).unwrap())
}

#[cfg(unix)]
pub(super) fn killed_import(repo: &Path, archive: &Path, tag: &str) -> std::process::Child {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let marker = std::env::temp_dir().join(format!("{tag}-marker-{}", support::unique_suffix()));
    let _ = std::fs::remove_file(&marker);
    let child = support::prikk(repo)
        .env("PRIKK_ARCHIVE_IMPORT_BLOCK_AFTER_N_FOR_TEST", "2")
        .env("PRIKK_ARCHIVE_IMPORT_BLOCKED_MARKER_FOR_TEST", &marker)
        .args(["archive", "import"])
        .arg(archive)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn prikk archive import");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "the import never reached the seam"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_file(&marker);
    child
}

#[cfg(unix)]
pub(super) fn unlock_what_a_kill_left(repo: &Path) {
    let listing = run(repo, &["unlock"]);
    for lock in String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter(|line| line.starts_with('/'))
    {
        support::ok(&run(repo, &["unlock", "--lock", lock, "--yes"]), "unlock");
    }
}

/// **An import, a second import, a refused import and a cancel each keep the same file.** Its identity is the inode, which Unix gives. **Red control:** the remove-and-create put back in
/// `write_journal` changes the file at the first import.
#[cfg(unix)]
#[test]
fn the_journal_file_is_the_same_file_through_every_kind_of_run() {
    let archive = an_archive_of_a_sender("s4d-same-file-sender");
    let repo = a_receiver("s4d-same-file");
    let origin = identity(&repo);

    // An import.
    support::ok(
        &run(&repo, &["archive", "import", archive.to_str().unwrap()]),
        "import",
    );
    assert_eq!(identity(&repo), origin, "after an import");
    assert_eq!(std::fs::metadata(journal(&repo)).unwrap().len(), 0);
    // A second import of the same archive (it lands nothing new, and still goes through the journal or not at all: either way the file stays).
    support::ok(
        &run(&repo, &["archive", "import", archive.to_str().unwrap()]),
        "second import",
    );
    assert_eq!(identity(&repo), origin, "after a second import");
    // A refused import: one bit of the archive changed.
    let damaged =
        std::env::temp_dir().join(format!("s4d-damaged-{}.prepo", support::unique_suffix()));
    let mut bytes = std::fs::read(&archive).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x01;
    std::fs::write(&damaged, bytes).unwrap();
    let refused = run(&repo, &["archive", "import", damaged.to_str().unwrap()]);
    assert_ne!(refused.status.code(), Some(0), "{}", text(&refused));
    assert_eq!(identity(&repo), origin, "after a refused import");
    assert_eq!(std::fs::metadata(journal(&repo)).unwrap().len(), 0);
    verify_is_zero(&repo, "after the three");

    // A cancel: an import killed after its journal, cut back by `doctor --cancel-import`.
    let other = a_receiver("s4d-same-file-cancel");
    let other_origin = identity(&other);
    let mut child = killed_import(&other, &archive, "s4d-cancel");
    child.kill().expect("SIGKILL");
    let _ = child.wait();
    assert!(
        std::fs::metadata(journal(&other)).unwrap().len() > 0,
        "the fixture: the kill left a journal"
    );
    assert_eq!(
        identity(&other),
        other_origin,
        "the import wrote into the same file"
    );
    unlock_what_a_kill_left(&other);
    let doctor = run(&other, &["doctor"]);
    let said = text(&doctor);
    let id = said
        .split("(id ")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_hexdigit)
                .collect::<String>()
        })
        .unwrap_or_else(|| panic!("no interrupted import in: {said}"));
    support::ok(&run(&other, &["doctor", "--cancel-import", &id]), "cancel");
    assert_eq!(identity(&other), other_origin, "after the cancel");
    assert_eq!(
        std::fs::metadata(journal(&other)).unwrap().len(),
        0,
        "the cancel empties it and keeps it"
    );
    verify_is_zero(&other, "after the cancel");
    // And the same import, run again, writes into the same file once more.
    support::ok(
        &run(&other, &["archive", "import", archive.to_str().unwrap()]),
        "the import again",
    );
    assert_eq!(identity(&other), other_origin, "after the import again");
    verify_is_zero(&other, "after the import again");

    let _ = std::fs::remove_file(archive);
    let _ = std::fs::remove_file(damaged);
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(other);
}

/// **A second import starting while one runs**: `create_new` used to refuse it at the journal; the locks the first holds from before its journal to its commit point refuse it first, and
/// the first's journal is as it was. The same archive is the one case that gets as far as the lock (a different archive is refused by the journal it reads, as before).
/// **Each lock alone refuses it** (the four container locks and the active lock are held to the commit point), so there is no run of this test with one lock removed that is red; the
/// refusal that does not depend on them is the journal's own: `write_journal_refuses_a_journal_that_is_not_empty_and_leaves_it_as_it_was` (store), red when its check is taken out.
#[cfg(unix)]
#[test]
fn a_second_import_while_one_runs_is_refused_and_leaves_the_first_journal_as_it_was() {
    let archive = an_archive_of_a_sender("s4d-concurrent-sender");
    let repo = a_receiver("s4d-concurrent");
    let mut first = killed_import(&repo, &archive, "s4d-concurrent");
    let before = std::fs::read(journal(&repo)).unwrap();
    assert!(
        !before.is_empty(),
        "the fixture: the first import's journal is written and it holds the locks"
    );
    let second = run(&repo, &["archive", "import", archive.to_str().unwrap()]);
    assert_eq!(second.status.code(), Some(1), "{}", text(&second));
    assert!(
        text(&second).contains("lock"),
        "refused by a lock: {}",
        text(&second)
    );
    assert!(
        !text(&second).contains("failed its own checksum"),
        "{}",
        text(&second)
    );
    assert_eq!(
        std::fs::read(journal(&repo)).unwrap(),
        before,
        "the first import's journal is as it was"
    );
    first.kill().expect("SIGKILL");
    let _ = first.wait();
    unlock_what_a_kill_left(&repo);
    // The first import's journal resumes with the same import, as it did.
    support::ok(
        &run(&repo, &["archive", "import", archive.to_str().unwrap()]),
        "the same import again",
    );
    assert_eq!(std::fs::metadata(journal(&repo)).unwrap().len(), 0);
    verify_is_zero(&repo, "after the resume");
    let _ = std::fs::remove_file(archive);
    let _ = std::fs::remove_dir_all(repo);
}

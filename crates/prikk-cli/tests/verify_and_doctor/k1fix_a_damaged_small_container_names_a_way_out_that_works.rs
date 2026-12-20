//! 0.70.0 1a-fix: **a damaged author key, trust key or trust policy container is reported with a way out that works, not with `doctor`.**
//!
//! From 0.48.0 to 0.69.0 `verify` said *<container> has a damaged entry; run doctor for diagnosis (nothing is repaired automatically)*, and `doctor`, which runs the same stage,
//! said it back: a way out that led nowhere. No command repairs a damaged entry in place. The sentence now says so and names the ways out; **each is run here, to `verify` exit 0**:
//! * the copy of the repository's own `.prikk/` taken before the damage (all three containers);
//! * the author key container: a new repository that trusts the same maintainer keys (`trust maintainer add`, or `trust import`), given the history by
//!   `archive import <archive> --adopt` of an earlier archive;
//! * the two trust containers: a new repository (`init`) given the trust record by `trust import` of a `trust export` file taken before the damage, and the history by
//!   `archive import <archive> --adopt`. **An archive alone does not bring the trust back**, which this file also holds (the same steps without the `trust import` leave `verify` failing).
//!
//! **`verify` exit 0 is not the test of a way out: the user's branch and files are.** A plain `archive import` puts the history beside the branch (`remotes/heads/main`) and leaves `heads/main`
//! empty, with `verify` at 0 (1a-fix-2). Each way is held to what the user gets back: `log` of `heads/main` lists the same blocks as before the damage, the worktree holds the files, and
//! `trust author list` lists the author key.
//!
//! **Red controls** (`.git-exclude/logs/0.70.0-series-1a-fix/red-controls-fix.txt`): `verify/objects.rs` printing *run doctor for diagnosis* again fails every case, in `verify` and in
//! `doctor`; the way run without `--adopt` fails on `heads/main`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

/// One container, the repository it is damaged in, and how a new repository is given the trust it needs.
struct Case {
    /// What the sentence calls the container.
    name: &'static str,
    /// The file under `.prikk/trust/`.
    file: &'static str,
    /// The repository format of the repository that holds records in this container (the two trust containers hold records only in formats 6, 7 and 8).
    format: Option<u8>,
    /// What the sentence says is the second way, in words the test holds it to.
    second_way: &'static [&'static str],
}

const CASES: [Case; 3] = [
    Case {
        name: "author key container",
        file: "author-keys.container",
        format: None,
        second_way: &[
            "a new repository that trusts the same maintainer keys (`prikk trust maintainer add` of each key, or `prikk trust import` of a `prikk trust export` file)",
            "`prikk archive import <archive> --adopt`",
        ],
    },
    Case {
        name: "trust key container",
        file: "keys.container",
        format: Some(8),
        second_way: &[
            "a new repository (`prikk init`) given the trust record by `prikk trust import` of a `prikk trust export` file taken before the damage",
            "`prikk archive import <archive> --adopt` of an earlier archive (an archive carries no trust record)",
        ],
    },
    Case {
        name: "trust policy container",
        file: "policy-a.container",
        format: Some(8),
        second_way: &[
            "a new repository (`prikk init`) given the trust record by `prikk trust import` of a `prikk trust export` file taken before the damage",
            "`prikk archive import <archive> --adopt` of an earlier archive (an archive carries no trust record)",
        ],
    },
];

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `prikk log --ref heads/main`, without its first line (the repository's own path).
fn branch_log(repo: &Path) -> String {
    let log = text(&run(repo, &["log", "--ref", "heads/main"]));
    log.split_once('\n')
        .map(|(_, rest)| rest.to_string())
        .unwrap_or_default()
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// A copy of `from` at `to`, every file with its mode.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// What a user has before the damage: the repository, a copy of its `.prikk/`, a `trust export` file and an archive.
struct Backups {
    /// `prikk log --ref heads/main` before the damage.
    log: String,
    prikk_copy: PathBuf,
    trust_export: PathBuf,
    archive: PathBuf,
}

fn repository_with_backups(case: &Case) -> (PathBuf, Backups) {
    let repo = support::unique_repo(&format!("k1fix-{}", case.file.replace('.', "-")));
    match case.format {
        Some(format) => support::init_at_format(&repo, format),
        None => support::init(&repo),
    }
    for file in ["a.txt", "b.txt"] {
        std::fs::write(repo.join(file), format!("{file}\n")).unwrap();
        support::ok(&support::commit(&repo, "heads/main", file), "commit");
        support::ok(&support::seal(&repo, "heads/main"), "seal");
    }
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    let log = branch_log(&repo);
    assert!(
        log.matches("block ").count() >= 2,
        "two sealed blocks: {log}"
    );

    let backups = support::unique_repo("k1fix-backups");
    let prikk_copy = backups.join("prikk-copy");
    copy_dir(&repo.join(".prikk"), &prikk_copy);
    let trust_export = backups.join("trust.export");
    support::ok(
        &run(&repo, &["trust", "export", trust_export.to_str().unwrap()]),
        "trust export",
    );
    let archive = backups.join("backup.parchive");
    support::ok(
        &run(&repo, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    (
        repo,
        Backups {
            log,
            prikk_copy,
            trust_export,
            archive,
        },
    )
}

/// One byte of the middle of the container flipped: an entry with sound bytes after it, which is interior damage and not a tail.
fn damage(repo: &Path, case: &Case) {
    let path = repo.join(".prikk/trust").join(case.file);
    let mut bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.is_empty(), "{}: a record to damage", case.name);
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(&path, bytes).unwrap();
}

#[test]
fn verify_and_doctor_name_a_way_out_for_each_container_and_never_doctor() {
    for case in &CASES {
        let (repo, _backups) = repository_with_backups(case);
        damage(&repo, case);
        let mut sentences = Vec::new();
        for command in ["verify", "doctor"] {
            let ran = run(&repo, &[command]);
            let said = text(&ran);
            assert_eq!(
                ran.status.code(),
                Some(1),
                "{} / {command}: exit\n{said}",
                case.name
            );
            assert!(
                said.contains(&format!(
                    "{} has a damaged entry; no repair exists -- preserve the repository; the way out is a copy of this repository's own `.prikk/` directory from a backup taken before the damage, or ",
                    case.name
                )),
                "{} / {command}: the sentence names the container and the copy\n{said}",
                case.name
            );
            for part in case.second_way {
                assert!(
                    said.contains(part),
                    "{} / {command}: the sentence names `{part}`\n{said}",
                    case.name
                );
            }
            assert!(
                !said.contains("run doctor for diagnosis"),
                "{} / {command}: the way out must not be `doctor`, which prints this same sentence\n{said}",
                case.name
            );
            sentences.push(
                said.lines()
                    .find(|line| line.contains("has a damaged entry"))
                    .unwrap()
                    .to_string(),
            );
        }
        assert_eq!(
            sentences[0], sentences[1],
            "{}: `verify` and `doctor` say the same",
            case.name
        );
        // No command the sentence could be read to name repairs it in place.
        assert_ne!(
            run(&repo, &["doctor", "--repair-tails"]).status.code(),
            Some(0)
        );
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(1));
    }
}

#[test]
fn the_copy_of_prikk_the_sentence_names_brings_each_container_back_to_verify_zero() {
    for case in &CASES {
        let (repo, backups) = repository_with_backups(case);
        damage(&repo, case);
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(1));
        let restored = support::unique_repo("k1fix-restored");
        copy_dir(&backups.prikk_copy, &restored.join(".prikk"));
        let verified = run(&restored, &["verify"]);
        assert_eq!(
            verified.status.code(),
            Some(0),
            "{}: verify over the copy\n{}",
            case.name,
            text(&verified)
        );
        assert_eq!(
            branch_log(&restored),
            backups.log,
            "{}: `heads/main` holds the blocks it held before the damage",
            case.name
        );
    }
}

/// A new repository given trust, then `archive import <archive> --adopt` (or, for the control, without `--adopt`).
fn restore_into_a_new_repository(case: &Case, backups: &Backups, adopt: bool) -> PathBuf {
    let new = support::unique_repo("k1fix-new");
    support::init(&new);
    if case.format.is_none() {
        // The author key container: the new repository trusts the same maintainer keys; the archive carries the author keys.
        support::trust_maintainer(&new);
    } else {
        // The trust containers: the trust record comes from the export, not from the archive.
        support::ok(
            &run(
                &new,
                &["trust", "import", backups.trust_export.to_str().unwrap()],
            ),
            "trust import",
        );
    }
    let archive = backups.archive.to_str().unwrap();
    let imported = if adopt {
        run(&new, &["archive", "import", archive, "--adopt"])
    } else {
        run(&new, &["archive", "import", archive])
    };
    support::ok(&imported, "archive import");
    new
}

/// What the user gets back: `heads/main` lists the blocks it listed before the damage, the worktree holds the files, and the author key is listed.
fn assert_the_branch_and_files_are_back(case: &Case, backups: &Backups, new: &Path) {
    let verified = run(new, &["verify"]);
    assert_eq!(
        verified.status.code(),
        Some(0),
        "{}: verify over the new repository\n{}",
        case.name,
        text(&verified)
    );
    assert_eq!(
        branch_log(new),
        backups.log,
        "{}: `heads/main` holds the blocks it held before the damage",
        case.name
    );
    for file in ["a.txt", "b.txt"] {
        assert_eq!(
            std::fs::read_to_string(new.join(file)).unwrap_or_default(),
            format!("{file}\n"),
            "{}: the worktree holds {file}",
            case.name
        );
    }
    let listed = text(&run(new, &["trust", "author", "list"]));
    assert!(
        listed.contains(support::AUTHOR_KEY_ID),
        "{}: the author key is listed again\n{listed}",
        case.name
    );
}

#[test]
fn the_new_repository_the_sentence_names_brings_the_branch_and_files_back_for_each_container() {
    for case in &CASES {
        let (repo, backups) = repository_with_backups(case);
        damage(&repo, case);
        let new = restore_into_a_new_repository(case, &backups, true);
        assert_the_branch_and_files_are_back(case, &backups, &new);
    }
}

/// **`verify` exit 0 is not the way out:** the same steps with a plain `archive import` also leave `verify` at 0, and `heads/main` empty and the worktree without the files. This is what
/// the sentence must not send a user to, and what the test above would not notice if it asked only for `verify` 0.
#[test]
fn a_plain_archive_import_passes_verify_and_leaves_the_branch_empty() {
    let case = &CASES[0];
    let (repo, backups) = repository_with_backups(case);
    damage(&repo, case);
    let new = restore_into_a_new_repository(case, &backups, false);
    assert_eq!(run(&new, &["verify"]).status.code(), Some(0));
    assert_ne!(
        branch_log(&new),
        backups.log,
        "a plain import leaves `heads/main` without the blocks"
    );
    assert!(!new.join("a.txt").exists() && !new.join("b.txt").exists());
}

/// **An archive alone does not bring the trust back**, which is why the sentence names `trust import` first for the two trust containers: a new repository given only the archive, even
/// with `--adopt`, has no trusted maintainer, and `verify` fails there (the order is trust first, then `--adopt`).
#[test]
fn an_archive_alone_does_not_bring_the_trust_back() {
    let case = &CASES[1];
    let (repo, backups) = repository_with_backups(case);
    damage(&repo, case);
    let new = support::unique_repo("k1fix-archive-only");
    support::init(&new);
    support::ok(
        &run(
            &new,
            &[
                "archive",
                "import",
                backups.archive.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "archive import --adopt",
    );
    assert_eq!(run(&new, &["verify"]).status.code(), Some(1));
}

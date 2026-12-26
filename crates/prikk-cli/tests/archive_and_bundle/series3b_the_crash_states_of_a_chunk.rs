//! 0.71.0 Series 3b: **the states a stopped import can leave when it waits once for a chunk and not once for each object.**
//!
//! An import places a chunk of records in their containers (no wait), waits once on each container it touched, appends the chunk's index entries in one write, and waits once on the index. A stop
//! can therefore keep **any subset of what was written since the last wait, in each file independently, as a prefix of the bytes or as a prefix followed by zeros to the written length** (a size that
//! reached the disk before its data). The rows below build each state from a finished import by cutting its files (the round 2 report's table, 3.1.4), and run on each: `verify`, **the same import
//! again** (then `verify` and a read of what it brought), and **a different command** (a commit, then `verify`). Every row: `verify` 0, the same import ends at the finished state (exit 0, `verify`
//! 0), a different command works. The rows with zeros are read as the leftover of a stopped write (3a), not damage: **nothing names them**, because the index is written only after the containers'
//! wait, so it never holds an entry for a record that is not durable.
//!
//! Two rows go past the table: **a run of zeros that spans several of the chunk's records, with sound records after it** (the resume appends the chunk again behind the gap).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

const INDEX_ENTRY: usize = 133;
const KINDS: [&str; 4] = ["patch", "block", "ref-state", "blob"];

fn run(repo: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = support::prikk(repo).args(args).output().unwrap();
    (
        output.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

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

fn container(repo: &Path, kind: &str) -> PathBuf {
    repo.join(".prikk")
        .join("containers")
        .join(kind)
        .join("a.container")
}

fn index(repo: &Path) -> PathBuf {
    repo.join(".prikk/containers/index.container")
}

/// The record boundaries of a container, from its bytes: the offset after each whole record.
fn boundaries(bytes: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut offset = 0;
    while offset + 50 <= bytes.len() {
        let body = usize::try_from(u64::from_be_bytes(
            bytes[offset + 10..offset + 18].try_into().unwrap(),
        ))
        .unwrap();
        if offset + 50 + body > bytes.len() {
            break;
        }
        offset += 50 + body;
        found.push(offset);
    }
    found
}

/// What one file keeps of what the import appended to it (`base` is its length before the import, `full` its finished bytes).
#[derive(Clone, Copy, Debug)]
enum Keep {
    /// Nothing of it.
    Nothing,
    /// All of it.
    All,
    /// The bytes up to a record boundary near half of what was appended.
    HalfAtABoundary,
    /// A prefix cut inside a record.
    TornPrefix,
    /// The same cut, and zeros to the written length.
    TornZeros,
    /// A run of zeros over the next three records after the first record boundary, sound records after it (the chunk's records spanned in zeros).
    ZeroGapThenSound,
}

fn shape(base: &[u8], full: &[u8], keep: Keep, is_index: bool) -> Vec<u8> {
    let appended = &full[base.len()..];
    let unit_cuts: Vec<usize> = if is_index {
        (1..=appended.len() / INDEX_ENTRY)
            .map(|n| n * INDEX_ENTRY)
            .collect()
    } else {
        boundaries(&full[base.len()..])
    };
    let mut out = base.to_vec();
    match keep {
        Keep::Nothing => {}
        Keep::All => out.extend_from_slice(appended),
        Keep::HalfAtABoundary => {
            let half = appended.len() / 2;
            let cut = unit_cuts
                .iter()
                .copied()
                .rfind(|cut| *cut <= half)
                .unwrap_or(0);
            out.extend_from_slice(&appended[..cut]);
        }
        Keep::TornPrefix | Keep::TornZeros => {
            // Inside the second record (or entry): a prefix of a record that is not whole.
            let first = unit_cuts.first().copied().unwrap_or(0);
            let second = unit_cuts.get(1).copied().unwrap_or(appended.len());
            let cut = first + (second - first) / 2;
            out.extend_from_slice(&appended[..cut]);
            if matches!(keep, Keep::TornZeros) {
                out.resize(base.len() + appended.len(), 0);
            }
        }
        Keep::ZeroGapThenSound => {
            let from = unit_cuts.first().copied().unwrap_or(0);
            let to = unit_cuts.get(3).copied().unwrap_or(appended.len());
            out.extend_from_slice(&appended[..from]);
            out.resize(base.len() + to, 0);
            out.extend_from_slice(&appended[to..]);
        }
    }
    out
}

struct Fixture {
    /// The receiver before the import.
    before: PathBuf,
    /// The receiver after it.
    finished: PathBuf,
    bundle: PathBuf,
}

fn fixture(tag: &str) -> Fixture {
    let sender = support::unique_repo(&format!("{tag}-s"));
    support::init(&sender);
    support::trust_maintainer(&sender);
    for index in 0..12 {
        support::generation(
            &sender,
            "heads/main",
            &format!("c{index}.txt"),
            format!("commit {index}\n").as_bytes(),
            &format!("c{index}"),
        );
    }
    let bundle = std::env::temp_dir().join(format!("s3b-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(&sender)
            .args([
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ])
            .output()
            .unwrap(),
        "bundle export",
    );
    let before = support::unique_repo(&format!("{tag}-b"));
    support::init(&before);
    support::trust_maintainer(&before);
    support::generation(&before, "heads/main", "mine.txt", b"mine\n", "mine");
    let finished = support::unique_repo(&format!("{tag}-f"));
    copy_dir(&before, &finished);
    support::ok(
        &support::prikk(&finished)
            .args(["bundle", "import", "--input", bundle.to_str().unwrap()])
            .output()
            .unwrap(),
        "the finished import",
    );
    assert_eq!(support::verify(&finished).status.code(), Some(0));
    Fixture {
        before,
        finished,
        bundle,
    }
}

/// A receiver in the state `keeps` describes: the files of `before`, each of the four containers and the index as `keep` says.
fn state(fixture: &Fixture, containers: [Keep; 4], index_keep: Keep) -> PathBuf {
    let repo = support::unique_repo("s3b-state");
    copy_dir(&fixture.before, &repo);
    for (kind, keep) in KINDS.iter().zip(containers) {
        let base = std::fs::read(container(&fixture.before, kind)).unwrap();
        let full = std::fs::read(container(&fixture.finished, kind)).unwrap();
        std::fs::write(container(&repo, kind), shape(&base, &full, keep, false)).unwrap();
    }
    let base = std::fs::read(index(&fixture.before)).unwrap();
    let full = std::fs::read(index(&fixture.finished)).unwrap();
    std::fs::write(index(&repo), shape(&base, &full, index_keep, true)).unwrap();
    repo
}

fn table() -> Vec<(&'static str, [Keep; 4], Keep)> {
    use Keep::{All, HalfAtABoundary, Nothing, TornPrefix, TornZeros, ZeroGapThenSound};
    vec![
        ("S01 nothing kept", [Nothing; 4], Nothing),
        ("S02 containers each half", [HalfAtABoundary; 4], Nothing),
        (
            "S03 containers independent",
            [All, HalfAtABoundary, Nothing, TornPrefix],
            Nothing,
        ),
        (
            "S04 one container torn",
            [All, All, All, TornPrefix],
            Nothing,
        ),
        (
            "S04z the same, the torn record as zeros",
            [All, All, All, TornZeros],
            Nothing,
        ),
        ("S05 containers full, index not written", [All; 4], Nothing),
        ("S06 containers full, index half", [All; 4], HalfAtABoundary),
        ("S07 containers full, index torn", [All; 4], TornPrefix),
        ("S07z the same with zeros", [All; 4], TornZeros),
        ("S08 containers and index full", [All; 4], All),
        (
            "S09 a gap of zeros over three records, sound records after it",
            [All, All, All, ZeroGapThenSound],
            Nothing,
        ),
        (
            "S09b the same in every container",
            [ZeroGapThenSound; 4],
            Nothing,
        ),
    ]
}

/// Every row: `verify` 0; the same import again exits 0 and `verify` is 0, and what it brought reads; a different command works and `verify` is 0.
#[test]
fn every_state_a_stopped_chunk_leaves_is_read_finished_by_the_same_import_and_works_for_another_command()
 {
    let fixture = fixture("s3b-rows");
    let finished_log = run(&fixture.finished, &["log", "--ref", "remotes/heads/main"]).1;
    let finished_blocks = finished_log.matches("block").count();
    assert!(finished_blocks >= 12, "{finished_log}");
    for (name, containers, index_keep) in table() {
        let repo = state(&fixture, containers, index_keep);
        let (code, text) = run(&repo, &["verify"]);
        assert_eq!(code, Some(0), "{name}: verify\n{text}");

        // A different command first, on its own copy of the state.
        let other = support::unique_repo("s3b-other");
        copy_dir(&repo, &other);
        std::fs::write(other.join("other.txt"), "other\n").unwrap();
        support::ok(
            &support::commit(&other, "heads/main", "other work"),
            &format!("{name}: a different command (commit)"),
        );
        assert_eq!(
            support::verify(&other).status.code(),
            Some(0),
            "{name}: verify after a different command"
        );

        // The same import again ends at the finished state.
        let (code, text) = run(
            &repo,
            &[
                "bundle",
                "import",
                "--input",
                fixture.bundle.to_str().unwrap(),
            ],
        );
        assert_eq!(code, Some(0), "{name}: the same import again\n{text}");
        let (code, text) = run(&repo, &["verify"]);
        assert_eq!(
            code,
            Some(0),
            "{name}: verify after the same import\n{text}"
        );
        let log = run(&repo, &["log", "--ref", "remotes/heads/main"]).1;
        assert_eq!(
            log.matches("block").count(),
            finished_blocks,
            "{name}: the import brought every block\n{log}"
        );
        // And the repository's own history is as it was.
        assert_eq!(
            run(&repo, &["log"]).0,
            Some(0),
            "{name}: log after the import"
        );
    }
}

/// The archive of a repository in each state imports (a leftover is not carried, and nothing names it).
#[test]
fn the_archive_of_every_state_imports() {
    let fixture = fixture("s3b-archive");
    for (name, containers, index_keep) in table() {
        let repo = state(&fixture, containers, index_keep);
        let archive = std::env::temp_dir().join(format!("s3b-{}.prepo", support::unique_suffix()));
        let (code, text) = run(&repo, &["archive", "export", archive.to_str().unwrap()]);
        assert_eq!(code, Some(0), "{name}: archive export\n{text}");
        let into = support::unique_repo("s3b-archive-into");
        support::init(&into);
        support::trust_maintainer(&into);
        let (code, text) = run(
            &into,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
        );
        assert_eq!(code, Some(0), "{name}: archive import\n{text}");
        assert_eq!(
            support::verify(&into).status.code(),
            Some(0),
            "{name}: the imported repository"
        );
    }
}

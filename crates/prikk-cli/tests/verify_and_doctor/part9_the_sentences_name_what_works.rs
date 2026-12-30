//! 0.73.0 step 1, part 9, rows 8, 9, 10 and 11: **a sentence names what works, and the commands it names do what it says**, through the compiled binary.
//! Row 8: an incomplete record at the end of an object container where nothing needed is missing is *nothing to repair, run the stopped command again* in `doctor`, and where something is missing it
//! says what is missing. Rows 9 and 10: over a damaged queue the way out and `archive export`'s refusal name the bundle of each branch first, while the sealed history reads, and the commands they name
//! run. Row 11: `prikk help diff` does not say a bare `diff` writes nothing.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn prikk(home: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_prikk"))
        .current_dir(cwd)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home)
        .env_remove("PRIKK_AUTHOR_SEED")
        .env_remove("PRIKK_MAINTAINER_SEED")
        .env_remove("PRIKK_AUTHOR_SEED_FILE")
        .env_remove("PRIKK_MAINTAINER_SEED_FILE")
        .env_remove("PRIKK_AUTHOR_KEY_ID")
        .env_remove("PRIKK_MAINTAINER_KEY_ID")
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A repository with one sealed commit and one queued one.
fn repository(tag: &str) -> (PathBuf, PathBuf) {
    let home = support::unique_repo(&format!("p9-{tag}-home"));
    let repo = support::unique_repo(&format!("p9-{tag}"));
    let parent = repo.parent().unwrap().to_path_buf();
    let _ = std::fs::remove_dir_all(&repo);
    assert!(
        prikk(&home, &parent, &["setup", repo.to_str().unwrap()])
            .status
            .success()
    );
    for (file, message, seal) in [("a.txt", "a", true), ("b.txt", "b", false)] {
        std::fs::write(repo.join(file), format!("{file}\n")).unwrap();
        assert!(
            prikk(&home, &repo, &["commit", "-m", message])
                .status
                .success()
        );
        if seal {
            assert!(
                prikk(&home, &repo, &["seal", "--allow-no-audit"])
                    .status
                    .success()
            );
        }
    }
    (home, repo)
}

/// **An incomplete end of an object container that holds nothing needed is said to be the end of a stopped command**: `doctor` says *nothing to repair ... run the stopped command again* and does
/// not say *no automated repair* beside a connectivity finding that is not there. Fails on the 0.72.0 sentence, which named neither.
#[test]
fn an_incomplete_end_of_an_object_container_where_nothing_is_missing_says_run_the_stopped_command_again()
 {
    let (home, repo) = repository("r8");
    let blobs: Vec<PathBuf> = std::fs::read_dir(repo.join(".prikk/containers/blob"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "container"))
        .collect();
    let blob = blobs
        .iter()
        .max_by_key(|path| std::fs::metadata(path).map_or(0, |meta| meta.len()))
        .expect("a blob container");
    let bytes = std::fs::read(blob).unwrap();
    let mut longer = bytes.clone();
    longer.extend_from_slice(&bytes[..20]);
    std::fs::write(blob, longer).unwrap();
    let doctor = text(&prikk(&home, &repo, &["doctor"]));
    assert!(
        doctor.lines().any(|line| {
            line.starts_with("  recommendation: nothing to repair: it is the end of a command that was stopped while it wrote")
                && line.contains("nothing needed is missing; run the stopped command again")
        }),
        "{doctor}"
    );
    let verify = text(&prikk(&home, &repo, &["verify"]));
    assert!(
        !verify.contains("no automated repair"),
        "verify does not say no repair where the end holds nothing needed: {verify}"
    );
}

/// **Over a damaged queue the way out and `archive export` name the bundle of each branch first, and the commands named run.** The queue's record is changed; `verify`'s way out names `prikk bundle
/// export --ref <branch> --output <file>` and `prikk branch list` **before** the sound-copy steps; `archive export` refuses naming the damage and the bundle, not `prikk seal` as the way on; and the
/// bundle of the branch, typed as printed, exits 0 with the queue still damaged. Fails where the bundle is not named first.
#[test]
fn over_a_damaged_queue_the_bundle_of_each_branch_comes_first_and_runs() {
    let (home, repo) = repository("r9");
    std::fs::write(repo.join("c.txt"), "c\n").unwrap();
    assert!(prikk(&home, &repo, &["commit", "-m", "c"]).status.success());
    let wal = repo.join(".prikk/active/default/queue.wal");
    let original = std::fs::read(&wal).unwrap();
    // Every damage of the queue whose way out is the sound copy (no command repairs it in place): the bundle of each branch comes before it, in each of them.
    let mut judged = 0;
    for at in (24..original.len()).step_by(5) {
        let mut bytes = original.clone();
        bytes[at] ^= 0xFF;
        std::fs::write(&wal, bytes).unwrap();
        let verify = text(&prikk(&home, &repo, &["verify"]));
        for way in verify
            .lines()
            .filter(|line| line.starts_with("way out [") && line.contains("prikk setup <new-dir>"))
        {
            let bundle = way.find("prikk bundle export --ref <branch> --output <file>");
            let setup = way.find("prikk setup <new-dir>");
            assert!(
                bundle.is_some() && bundle < setup && way.contains("`prikk branch list`"),
                "byte {at}: the bundle comes before the sound copy: {way}"
            );
            judged += 1;
        }
    }
    assert!(
        judged > 0,
        "no damage of the queue ended in the sound copy: the control judged nothing"
    );
    // A record that was substituted is never repaired in place: its way out is the one above, and `archive export` refuses over the damaged queue.
    let mut bytes = original.clone();
    bytes[original.len() / 3] ^= 0xFF;
    std::fs::write(&wal, bytes).unwrap();
    let export = prikk(&home, &repo, &["archive", "export", "x.prepo"]);
    let said = text(&export);
    assert_eq!(export.status.code(), Some(1), "{said}");
    assert!(
        said.contains("the queue of session \"default\" is damaged")
            && said.contains("prikk bundle export --ref <branch> --output <file>"),
        "{said}"
    );
    let file = repo.join("main.bundle");
    let bundled = prikk(
        &home,
        &repo,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            file.to_str().unwrap(),
        ],
    );
    assert!(bundled.status.success(), "{}", text(&bundled));
    assert!(prikk(&home, &repo, &["branch", "list"]).status.success());
    assert!(
        std::fs::metadata(&file).unwrap().len() > 0,
        "the bundle holds the sealed history"
    );
}

/// **`help diff` does not say a bare `diff` writes nothing**: it can write the replay-verified cache, best effort. Fails on the line that said *writes nothing*.
#[test]
fn the_help_of_diff_says_what_a_bare_diff_may_write() {
    let (home, repo) = repository("r11");
    let help = text(&prikk(&home, &repo, &["help", "diff"]));
    assert!(
        help.contains("changes no history")
            && help.contains(".prikk/cache/replay-verified-blocks.v1")
            && !help.contains("writes nothing"),
        "{help}"
    );
}

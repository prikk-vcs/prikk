//! 0.73.0 step 1, part 15: **`status` says when the next `commit` will refuse over the queue**, through the compiled binary. A record damaged in the middle (or the first), the last one, or an incomplete
//! end: `status` printed the queue it could read and said nothing, and the next `commit` and `seal` refused. Now one warning line says *the next commit or seal will refuse:* and the reason, the words
//! `commit` prints (it asks the same functions), exit `0`; `status --format json` carries the same reason as `queue.next_commit_refusal` (`null` where nothing refuses). For an incomplete end the
//! reason names `prikk doctor --repair-wal-tail`; for a damaged record it says that `prikk verify` names the way out.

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

const WAL: &str = ".prikk/active/default/queue.wal";
const WARNING: &str = "warning: the next commit or seal will refuse: ";

/// A repository with one sealed commit and `queued` commits queued; the byte offsets at which each queued record starts, and the end.
fn repository(tag: &str, queued: usize) -> (PathBuf, PathBuf, Vec<usize>) {
    let home = support::unique_repo(&format!("p15-{tag}-home"));
    let repo = support::unique_repo(&format!("p15-{tag}"));
    let parent = repo.parent().unwrap().to_path_buf();
    let _ = std::fs::remove_dir_all(&repo);
    assert!(
        prikk(&home, &parent, &["setup", repo.to_str().unwrap()])
            .status
            .success()
    );
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    assert!(
        prikk(&home, &repo, &["commit", "-m", "one"])
            .status
            .success()
    );
    assert!(
        prikk(&home, &repo, &["seal", "--allow-no-audit"])
            .status
            .success()
    );
    let mut starts = vec![std::fs::metadata(repo.join(WAL)).unwrap().len() as usize];
    for index in 0..queued {
        std::fs::write(repo.join(format!("q{index}.txt")), format!("{index}\n")).unwrap();
        assert!(
            prikk(&home, &repo, &["commit", "-m", &format!("q{index}")])
                .status
                .success()
        );
        starts.push(std::fs::metadata(repo.join(WAL)).unwrap().len() as usize);
    }
    (home, repo, starts)
}

fn damage(repo: &Path, offset: usize) {
    let path = repo.join(WAL);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[offset] ^= 0xFF;
    std::fs::write(&path, bytes).unwrap();
}

/// The reason in the text of `status`, `None` where the warning is not printed.
fn warned(home: &Path, repo: &Path) -> Option<String> {
    let status = prikk(home, repo, &["status"]);
    assert_eq!(status.status.code(), Some(0), "{}", text(&status));
    text(&status)
        .lines()
        .find_map(|line| line.strip_prefix(WARNING))
        .map(str::to_string)
}

/// The reason in the JSON of `status`, `None` where it is `null`.
fn reason_in_json(home: &Path, repo: &Path) -> Option<String> {
    let status = prikk(home, repo, &["status", "--format", "json"]);
    assert_eq!(status.status.code(), Some(0), "{}", text(&status));
    let document = support::json::parse(&String::from_utf8_lossy(&status.stdout));
    let field = document.get("queue").get("next_commit_refusal");
    if field.is_null() {
        None
    } else {
        Some(field.as_str().to_string())
    }
}

/// **A record damaged first, in the middle or last, and an incomplete end: `status` warns exactly where `commit` then refuses; a sound queue and an empty one say nothing.** The text and the JSON agree
/// (the same sentence), `status` exits `0`, a damaged record says that `prikk verify` names the way out (and `verify` does), and an incomplete end names `prikk doctor --repair-wal-tail`, which works:
/// `commit` goes through afterwards. Fails on 0.72.0, which listed the queue it could read and said nothing.
#[test]
fn status_warns_exactly_where_commit_then_refuses() {
    // Where each queued record starts is the same in every repository the shapes below make (the commits are the same bytes); a probe finds it.
    let (_home, _repo, starts) = repository("probe", 3);
    // the shapes: (name, a function that changes the queue)
    type Change = Box<dyn Fn(&Path)>;
    let first = starts[0] + 200;
    let middle = starts[1] + 200;
    let end = starts[2] + 200;
    let shapes: Vec<(&str, Change, bool)> = vec![
        ("sound", Box::new(|_| {}), false),
        (
            "first record damaged",
            Box::new(move |repo| damage(repo, first)),
            true,
        ),
        (
            "middle record damaged",
            Box::new(move |repo| damage(repo, middle)),
            true,
        ),
        (
            "last record damaged",
            Box::new(move |repo| damage(repo, end)),
            true,
        ),
        (
            "incomplete end",
            Box::new(|repo| {
                let mut bytes = std::fs::read(repo.join(WAL)).unwrap();
                bytes.extend_from_slice(&[7u8; 40]);
                std::fs::write(repo.join(WAL), bytes).unwrap();
            }),
            true,
        ),
    ];
    for (name, change, refuses) in shapes {
        let (home, repo, _) = repository(&format!("shape-{}", name.len()), 3);
        change(&repo);
        let warning = warned(&home, &repo);
        let in_json = reason_in_json(&home, &repo);
        assert_eq!(
            warning, in_json,
            "{name}: the text and the JSON say one sentence"
        );
        let committed = {
            std::fs::write(repo.join("z.txt"), "z\n").unwrap();
            prikk(&home, &repo, &["commit", "-m", "z"])
        };
        assert_eq!(
            warning.is_some(),
            !committed.status.success(),
            "{name}: status warns exactly where commit refuses: {warning:?} / {}",
            text(&committed)
        );
        assert_eq!(warning.is_some(), refuses, "{name}: {warning:?}");
        let Some(reason) = warning else { continue };
        if name == "incomplete end" {
            assert!(
                reason.contains("prikk doctor --repair-wal-tail"),
                "{name}: {reason}"
            );
            let repair = prikk(&home, &repo, &["doctor", "--repair-wal-tail"]);
            assert!(repair.status.success(), "{}", text(&repair));
            std::fs::write(repo.join("z.txt"), "z\n").unwrap();
            let again = prikk(&home, &repo, &["commit", "-m", "z"]);
            assert!(again.status.success(), "{name}: {}", text(&again));
            assert_eq!(warned(&home, &repo), None, "{name}: nothing refuses now");
        } else {
            // A damaged record names `prikk verify`; the damaged last commit keeps the sentence it always had.
            if reason.contains("damaged record") {
                assert!(
                    reason.contains("`prikk verify` names the way out"),
                    "{name}: {reason}"
                );
                let verify = prikk(&home, &repo, &["verify"]);
                assert!(
                    text(&verify).contains("way out ["),
                    "{name}: verify names the way out: {}",
                    text(&verify)
                );
            }
        }
    }
}

/// **An empty queue and a queue with nothing to refuse say nothing, and the JSON field is `null`, never absent.**
#[test]
fn a_sound_or_empty_queue_has_no_warning_and_a_null_field() {
    for queued in [0, 2] {
        let (home, repo, _) = repository(&format!("quiet-{queued}"), queued);
        assert_eq!(warned(&home, &repo), None);
        let status = text(&prikk(&home, &repo, &["status", "--format", "json"]));
        assert!(status.contains("\"next_commit_refusal\": null"), "{status}");
    }
}

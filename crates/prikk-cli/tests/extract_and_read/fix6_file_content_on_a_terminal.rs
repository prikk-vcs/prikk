//! 0.71.0 round 2, fix 1.6 (architect review v1): **file content on its way to a terminal has its control characters made visible; a pipe, a file and `--output` get the bytes.**
//!
//! `show`, `diff` and `cat` print what a file holds, and a file may hold an escape sequence that clears the screen or rewrites lines already shown. The one helper `log` and `status` use for a message
//! (`output/visible.rs`) is used, and only when standard output is a terminal. The terminal here is a real pseudo-terminal through util-linux's `script` (the control skips, saying why, where
//! there is none); the decision itself is also a unit test in `output/visible.rs` and `cat.rs`.
//!
//! **Red** with `for_a_terminal` answering the text unchanged: the pseudo-terminal output carries the raw `ESC` byte.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

use super::rfc157_cat::{on_a_terminal, util_linux_script};

const ESC: u8 = 0x1b;

fn repo() -> (PathBuf, String, String) {
    let repo = support::unique_repo("fix6-terminal");
    support::init(&repo);
    support::trust_maintainer(&repo);
    support::generation(&repo, "heads/main", "f.txt", b"one\n", "one");
    let first = tip(&repo);
    support::generation(&repo, "heads/main", "f.txt", b"two\x1b[2Jevil\n", "two");
    let second = tip(&repo);
    (repo, first, second)
}

fn tip(repo: &Path) -> String {
    let log = support::prikk(repo)
        .args(["log", "--ref", "heads/main", "--limit", "1"])
        .output()
        .unwrap();
    support::ok(&log, "log");
    String::from_utf8_lossy(&log.stdout)
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|word| word.len() == 64)
        .expect("log names a block")
        .to_string()
}

fn piped(repo: &Path, args: &[&str]) -> std::process::Output {
    let output = support::prikk(repo).args(args).output().unwrap();
    support::ok(&output, &args.join(" "));
    output
}

fn has_esc(bytes: &[u8]) -> bool {
    bytes.contains(&ESC)
}

fn shown(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).contains("\\u{1b}[2Jevil")
}

#[cfg(unix)]
#[test]
fn cat_diff_and_show_make_controls_visible_on_a_terminal_and_never_on_a_pipe() {
    let (repo, first, second) = repo();
    let commands: Vec<(&str, Vec<&str>)> = vec![
        ("cat", vec!["cat", "--path", "f.txt"]),
        (
            "diff",
            vec!["diff", "--from", first.as_str(), "--to", second.as_str()],
        ),
        ("show", vec!["show", second.as_str()]),
    ];
    // A pipe: the bytes, the escape included.
    for (name, args) in &commands {
        let output = piped(&repo, args);
        assert!(
            has_esc(&output.stdout),
            "{name} to a pipe: the bytes as they are"
        );
        assert!(!shown(&output.stdout), "{name} to a pipe is not rewritten");
    }
    // `cat --output`: the file holds the bytes.
    let destination = repo.join("copy.txt");
    piped(
        &repo,
        &[
            "cat",
            "--path",
            "f.txt",
            "--output",
            destination.to_str().unwrap(),
        ],
    );
    assert!(
        has_esc(&std::fs::read(&destination).unwrap()),
        "--output writes the bytes"
    );
    // A terminal.
    if let Err(reason) = util_linux_script() {
        println!("skipping the pseudo-terminal control: {reason}");
        return;
    }
    for (name, args) in &commands {
        let output = on_a_terminal(&repo, args);
        assert_eq!(output.status.code(), Some(0), "{name}");
        assert!(
            !has_esc(&output.stdout),
            "{name} on a terminal sends no escape: {:?}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            shown(&output.stdout),
            "{name} on a terminal shows it as a code point: {:?}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

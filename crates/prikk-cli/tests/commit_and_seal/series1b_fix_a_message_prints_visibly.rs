//! 0.71.0 round 1, fix 1.3 (architect review v1 §1.3): **text another person wrote is shown with its control characters made visible; the rest is shown as it is.**
//!
//! `prikk log` printed a message raw, a received one too (an escape sequence in someone else's message reached your terminal: it can set the title, clear lines, fake the next line of output; a lone
//! carriage return overwrites the line; a right-to-left override reorders what follows), and `status` escaped quotes and backslashes (`don\'t \"quote\" me`, `C:\\path`) with `escape_debug`.
//! One helper (`output::visible`): C0, DEL, C1 and the bidirectional controls shown as `\u{..}`; quotes, backslashes, other scripts and emoji as they are; a message's own lines kept (`log`); `status`
//! prints the first line that is not blank. JSON does not change.
//!
//! **Red control:** `visible` returning its input unchanged: the first test sees the raw bytes in `log`, `status` and `uncommit --plan-only`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

/// ESC, BEL, a C1 control (U+009B), a right-to-left override (U+202E) and a lone carriage return, in one message.
const HOSTILE: &str = "ok\u{1b}]0;OWNED\u{7}\u{9b}\u{202e}end\rfake line";

fn raw_bytes_in(text: &str) -> Vec<char> {
    text.chars()
        .filter(|ch| matches!(ch, '\u{1b}' | '\u{7}' | '\u{9b}' | '\u{202e}' | '\r'))
        .collect()
}

fn out(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn queued(repo: &Path, file: &str, message: &str) -> String {
    std::fs::write(repo.join(file), format!("{file}\n")).unwrap();
    let commit = support::commit(repo, "heads/main", message);
    support::ok(&commit, "commit");
    let status = support::prikk(repo)
        .args(["status", "--format", "json"])
        .output()
        .unwrap();
    let json = support::json::parse(&String::from_utf8_lossy(&status.stdout));
    json.get("queue").get("patches").as_array()[0]
        .get("patch_id")
        .as_str()
        .to_string()
}

/// A sealed history with the hostile message, delivered by a bundle to a repository that does not trust its key (so it lands under `remotes/`).
fn received_hostile(tag: &str) -> (PathBuf, PathBuf) {
    let sender = support::unique_repo(&format!("{tag}-s"));
    support::init(&sender);
    support::trust_maintainer(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"a\n", HOSTILE);
    let bundle =
        std::env::temp_dir().join(format!("r1fix-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(&sender)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&bundle)
            .output()
            .unwrap(),
        "bundle export",
    );
    let receiver = support::unique_repo(&format!("{tag}-r"));
    support::init(&receiver);
    let imported = support::prikk(&receiver)
        .args(["bundle", "import", "--input"])
        .arg(&bundle)
        .output()
        .unwrap();
    support::ok(&imported, "bundle import");
    (sender, receiver)
}

#[test]
fn a_message_with_controls_is_shown_visibly_by_log_status_and_uncommit() {
    // `log`, of a received message.
    let (_, receiver) = received_hostile("log");
    let log = out(&support::prikk(&receiver)
        .args(["log", "--ref", "remotes/heads/main", "--limit", "1"])
        .output()
        .unwrap());
    assert!(
        raw_bytes_in(&log).is_empty(),
        "raw bytes reach the terminal: {log:?}"
    );
    assert!(
        log.contains("ok\\u{1b}]0;OWNED\\u{7}\\u{9b}\\u{202e}end\\u{d}fake line"),
        "the message is there, with every control visible: {log:?}"
    );
    // `status` and `uncommit --plan-only`, of an own queued commit.
    let repo = support::unique_repo("r1fix-msg-own");
    support::init(&repo);
    let id = queued(&repo, "q.txt", HOSTILE);
    let status = out(&support::prikk(&repo).arg("status").output().unwrap());
    assert!(raw_bytes_in(&status).is_empty(), "{status:?}");
    assert!(status.contains("\\u{1b}]0;OWNED"), "{status:?}");
    let plan = out(&support::prikk(&repo)
        .args(["uncommit", &id, "--plan-only"])
        .output()
        .unwrap());
    assert!(raw_bytes_in(&plan).is_empty(), "{plan:?}");
    assert!(plan.contains("message: ok\\u{1b}]0;OWNED"), "{plan:?}");
}

#[test]
fn quotes_backslashes_other_scripts_and_emoji_are_shown_as_they_are() {
    let repo = support::unique_repo("r1fix-msg-plain");
    support::init(&repo);
    let messages = [
        "don't \"quote\" me",
        "C:\\path",
        "日本語 café ✓ 🙂",
        "\n\nthird line",
    ];
    for (index, message) in messages.iter().enumerate() {
        queued(&repo, &format!("f{index}.txt"), message);
    }
    let status = out(&support::prikk(&repo).arg("status").output().unwrap());
    for shown in [
        "don't \"quote\" me",
        "C:\\path",
        "日本語 café ✓ 🙂",
        "third line",
    ] {
        assert!(status.contains(shown), "{shown}: {status}");
    }
    assert!(
        !status.contains("don\\'t") && !status.contains("C:\\\\path"),
        "no debug escaping: {status}"
    );
    support::ok(&support::seal(&repo, "heads/main"), "seal");
    let log = out(&support::prikk(&repo)
        .args(["log", "--limit", "1"])
        .output()
        .unwrap());
    for shown in ["don't \"quote\" me", "C:\\path", "日本語 café ✓ 🙂"] {
        assert!(log.contains(shown), "{shown}: {log}");
    }
    // A message of several lines keeps its lines in `log`, as it did.
    assert!(log.contains("\n\nthird line"), "{log}");
}

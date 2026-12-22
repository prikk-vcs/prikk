//! 0.70.0 Series 4c-fix (3.1): **a branch already here is named so and nothing is written, as `bundle import --adopt` says it.** On a second `archive import --adopt` the archive's branch
//! landed as `remotes/heads/main` and the note named `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main`, which refuses (*has no patches to adopt since baseline*) in both
//! states below. Now, with a local branch of the name:
//!
//! * **at the archive's tip** -- *already here (the local branch heads/main is at this tip; …)*, `class` `already-at-tip`;
//! * **ahead of it** (its RefState chain contains the archive's tip) -- *already here (the local branch heads/main already contains this tip; …)*, `class` `rollback` (the archive's tip is a
//!   strict ancestor of the local one);
//!
//! in both: nothing is written (no `remotes/heads/main`, no object, no ref), exit 0, JSON `already_here: true`, `landed_as` the local branch, `adopted: false`. **Keyed and keyless**, text and
//! JSON. A branch that is **behind** the archive, and one that has **diverged**, are unchanged: they land as `remotes/heads/main`, say so, and are `already_here: false`.
//!
//! **Red controls** (on the commit sent, in the report): the same-tip case answering *no*; the contains case answering *no*.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A command as a repository **with** a maintainer key configured (`keyed`) or without one.
fn run(repo: &Path, keyed: bool, args: &[&str]) -> Output {
    let mut command = support::prikk(repo);
    if keyed {
        command
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            );
    }
    command.args(args).output().unwrap()
}

/// A sender whose `heads/main` has one generation, exported (`older`); then a second, exported again (`newer`). The older tip is a strict ancestor of the newer.
fn sender_with_two_archives(tag: &str) -> (PathBuf, PathBuf) {
    let sender = support::unique_repo(tag);
    support::init(&sender);
    let export = |name: &str| -> PathBuf {
        let file = std::env::temp_dir().join(format!(
            "s4cfix-{tag}-{name}-{}.prepo",
            support::unique_suffix()
        ));
        support::ok(
            &run(
                &sender,
                true,
                &["archive", "export", file.to_str().unwrap()],
            ),
            "archive export",
        );
        file
    };
    support::generation(&sender, "heads/main", "a.txt", b"one\n", "one");
    let older = export("older");
    support::generation(&sender, "heads/main", "b.txt", b"two\n", "two");
    let newer = export("newer");
    (older, newer)
}

fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

fn import(repo: &Path, keyed: bool, archive: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["archive", "import", archive.to_str().unwrap(), "--adopt"];
    args.extend_from_slice(extra);
    run(repo, keyed, &args)
}

fn holds_ref(repo: &Path, name: &str) -> bool {
    support::prikk(repo)
        .args(["log", "--ref", name])
        .output()
        .unwrap()
        .status
        .code()
        == Some(0)
}

/// Every file of the store except the caches and the import's own journal.
fn written(repo: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    support::store_bytes(repo)
        .into_iter()
        .filter(|(path, _)| {
            let path = path.to_string_lossy();
            !path.contains("/cache/") && !path.contains("/import/")
        })
        .collect()
}

fn landing_line(said: &str) -> String {
    said.lines()
        .find(|line| line.starts_with("heads/main: "))
        .unwrap_or_else(|| panic!("no line for heads/main: {said}"))
        .to_string()
}

/// The JSON `landings[]` entry of `heads/main`: `(already_here, landed_as, adopted, class)`.
fn json_landing(output: &Output) -> (bool, String, bool, String) {
    let value = parse(&String::from_utf8_lossy(&output.stdout));
    let entry = value
        .get("landings")
        .as_array()
        .iter()
        .find(|l| l.get("ref_name").as_str() == "heads/main")
        .unwrap_or_else(|| panic!("no heads/main landing: {}", text(output)))
        .clone();
    (
        entry.get("already_here").as_bool(),
        entry.get("landed_as").as_str().to_string(),
        entry.get("adopted").as_bool(),
        entry.get("class").as_str().to_string(),
    )
}

fn assert_nothing_written(repo: &Path, before: &std::collections::BTreeMap<PathBuf, Vec<u8>>) {
    let after = written(repo);
    let changed: Vec<_> = after
        .keys()
        .chain(before.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    assert!(changed.is_empty(), "nothing is written: {changed:?}");
}

/// **At the archive's tip**, keyed and keyless, text and JSON.
#[test]
fn a_branch_at_the_archives_tip_is_already_here_and_nothing_is_written() {
    for keyed in [true, false] {
        let (_, newer) = sender_with_two_archives(&format!("s4cfix-tip-sender-{keyed}"));
        let receiver = receiver(&format!("s4cfix-tip-{keyed}"));
        assert_eq!(import(&receiver, keyed, &newer, &[]).status.code(), Some(0));
        let before = written(&receiver);

        let again = import(&receiver, keyed, &newer, &[]);
        let said = text(&again);
        assert_eq!(again.status.code(), Some(0), "keyed={keyed}: {said}");
        assert_eq!(
            landing_line(&said),
            "heads/main: already here (the local branch heads/main is at this tip; nothing was written for it)",
            "keyed={keyed}: {said}"
        );
        assert!(
            !said.contains("prikk merge") && !said.contains("remotes/heads/main"),
            "keyed={keyed}: no merge is named, no pointer: {said}"
        );
        assert!(!holds_ref(&receiver, "remotes/heads/main"), "keyed={keyed}");
        assert_nothing_written(&receiver, &before);
        assert_eq!(
            support::prikk(&receiver)
                .arg("verify")
                .output()
                .unwrap()
                .status
                .code(),
            Some(0)
        );

        let json = import(&receiver, keyed, &newer, &["--format", "json"]);
        assert_eq!(
            json.status.code(),
            Some(0),
            "keyed={keyed}: {}",
            text(&json)
        );
        assert_eq!(
            json_landing(&json),
            (true, "heads/main".into(), false, "already-at-tip".into()),
            "keyed={keyed}"
        );
    }
}

/// **Ahead of the archive's tip** (the archive is the older of two exports), keyed and keyless, text and JSON: the local branch contains the tip; the class is `rollback`.
#[test]
fn a_branch_ahead_of_the_archives_tip_is_already_here_and_nothing_is_written() {
    for keyed in [true, false] {
        let (older, newer) = sender_with_two_archives(&format!("s4cfix-ahead-sender-{keyed}"));
        let receiver = receiver(&format!("s4cfix-ahead-{keyed}"));
        assert_eq!(import(&receiver, keyed, &newer, &[]).status.code(), Some(0));
        let before = written(&receiver);

        let behind = import(&receiver, keyed, &older, &[]);
        let said = text(&behind);
        assert_eq!(behind.status.code(), Some(0), "keyed={keyed}: {said}");
        assert_eq!(
            landing_line(&said),
            "heads/main: already here (the local branch heads/main already contains this tip; nothing was written for it)",
            "keyed={keyed}: {said}"
        );
        assert!(
            !said.contains("prikk merge") && !said.contains("remotes/heads/main"),
            "keyed={keyed}: {said}"
        );
        assert!(!holds_ref(&receiver, "remotes/heads/main"), "keyed={keyed}");
        assert_nothing_written(&receiver, &before);

        let json = import(&receiver, keyed, &older, &["--format", "json"]);
        assert_eq!(
            json.status.code(),
            Some(0),
            "keyed={keyed}: {}",
            text(&json)
        );
        assert_eq!(
            json_landing(&json),
            (true, "heads/main".into(), false, "rollback".into()),
            "keyed={keyed}"
        );
        assert_eq!(
            support::prikk(&receiver)
                .arg("verify")
                .output()
                .unwrap()
                .status
                .code(),
            Some(0)
        );
    }
}

/// **A branch that is behind the archive** (a fast-forward by `merge`) **is unchanged**: it lands as `remotes/heads/main`, says why, and is not *already here*.
#[test]
fn a_branch_behind_the_archive_is_as_it_was() {
    let (older, newer) = sender_with_two_archives("s4cfix-behind-sender");
    let receiver = receiver("s4cfix-behind");
    assert_eq!(import(&receiver, true, &older, &[]).status.code(), Some(0));
    let out = import(&receiver, true, &newer, &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let line = landing_line(&said);
    assert!(
        line.contains("landed as remotes/heads/main")
            && line.contains("a local branch heads/main already exists")
            && !line.contains("already here"),
        "{line}"
    );
    assert!(holds_ref(&receiver, "remotes/heads/main"));
    let json = import(&receiver, true, &newer, &["--format", "json"]);
    assert_eq!(
        json_landing(&json),
        (
            false,
            "remotes/heads/main".into(),
            false,
            json_landing(&json).3
        )
    );
}

/// **A diverged branch is unchanged:** the receiver's own `heads/main` holds a state of its own, so the archive lands as `remotes/heads/main` and `already_here` is `false`.
#[test]
fn a_diverged_branch_is_as_it_was() {
    let (_, newer) = sender_with_two_archives("s4cfix-diverged-sender");
    let receiver = receiver("s4cfix-diverged");
    support::generation(&receiver, "heads/main", "mine.txt", b"mine\n", "mine");
    let out = import(&receiver, true, &newer, &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let line = landing_line(&said);
    assert!(
        line.contains("landed as remotes/heads/main") && !line.contains("already here"),
        "{line}"
    );
    assert!(holds_ref(&receiver, "remotes/heads/main"));
    let json = import(&receiver, true, &newer, &["--format", "json"]);
    let (already_here, landed_as, adopted, _) = json_landing(&json);
    assert!(!already_here && !adopted);
    assert_eq!(landed_as, "remotes/heads/main");
}

//! 0.70.0 Series 4c (4.3): **a tag already here is named so and nothing is written.** `archive import --adopt` of an archive whose tag `tags/v1` the repository already holds *at the same block*
//! (the second import of the same archive) prints `already here` and writes nothing: no `remotes/tags/v1` beside the local tag. A tag at **another** block is as it was in 0.69.0 (the local tag is not
//! moved; the archive's copy lands as `remotes/tags/v1`, and the report says why). The JSON report's `landings[]` entry has `already_here`, always written: `true` for the first, `false` for every other.
//!
//! **Red control** (on the commit sent, by hand, in the report): `tag_already_here` returning `AnotherBlock` for a tag at the same block -- the first three cases fail.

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

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn sender(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "one");
    support::ok(
        &run(
            &repo,
            &["tag", "create", "tags/v1", "--target", "heads/main"],
        ),
        "tag create",
    );
    repo
}

fn archive_of(repo: &Path, tag: &str) -> PathBuf {
    let file = std::env::temp_dir().join(format!("s4c-{tag}-{}.prepo", support::unique_suffix()));
    support::ok(
        &run(repo, &["archive", "export", file.to_str().unwrap()]),
        "archive export",
    );
    file
}

fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

fn import(repo: &Path, archive: &Path, flags: &[&str]) -> Output {
    let mut args = vec!["archive", "import", archive.to_str().unwrap()];
    args.extend_from_slice(flags);
    run(repo, &args)
}

/// Whether the repository holds the ref `name` (a received copy, `remotes/tags/v1`, is not in `tag list`).
fn holds_ref(repo: &Path, name: &str) -> bool {
    run(repo, &["log", "--ref", name]).status.code() == Some(0)
}

/// What the import wrote that is not a cache or the import's own journal: the objects and the refs.
fn written(repo: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    support::store_bytes(repo)
        .into_iter()
        .filter(|(path, _)| {
            let path = path.to_string_lossy();
            !path.contains("/cache/") && !path.contains("/import/")
        })
        .collect()
}

fn tag_landing(json_text: &str) -> prikk_json_value::Landing {
    let value = parse(json_text);
    let landings = value.get("landings").as_array();
    let entry = landings
        .iter()
        .find(|l| l.get("ref_name").as_str() == "tags/v1")
        .unwrap_or_else(|| panic!("no tags/v1 landing: {json_text}"));
    prikk_json_value::Landing {
        already_here: entry.get("already_here").as_bool(),
        landed_as: entry.get("landed_as").as_str().to_string(),
        adopted: entry.get("adopted").as_bool(),
        class: entry.get("class").as_str().to_string(),
    }
}

mod prikk_json_value {
    pub struct Landing {
        pub already_here: bool,
        pub landed_as: String,
        pub adopted: bool,
        pub class: String,
    }
}

/// The same archive, adopted twice: the second says *already here*, writes no `remotes/tags/v1`, exits 0, and `verify` is 0 -- in text and in JSON.
#[test]
fn the_same_tag_at_the_same_block_says_already_here_and_writes_nothing() {
    let archive = archive_of(&sender("s4c-tag-same-sender"), "same");
    let receiver = receiver("s4c-tag-same");
    assert_eq!(
        import(&receiver, &archive, &["--adopt"]).status.code(),
        Some(0)
    );
    let before = written(&receiver);

    let again = import(&receiver, &archive, &["--adopt"]);
    let said = text(&again);
    assert_eq!(again.status.code(), Some(0), "{said}");
    let line = said
        .lines()
        .find(|l| l.starts_with("tags/v1: "))
        .unwrap_or_else(|| panic!("{said}"));
    assert!(
        line.starts_with(
            "tags/v1: already here (the local tag tags/v1 names this block; nothing was written for it)"
        ),
        "{line}"
    );
    assert!(!said.contains("remotes/tags/v1"), "{said}");
    assert!(!holds_ref(&receiver, "remotes/tags/v1"));
    assert_eq!(run(&receiver, &["verify"]).status.code(), Some(0));
    let after = written(&receiver);
    let changed: Vec<_> = after
        .keys()
        .chain(before.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    // The archive's branch is at its tip here too (4c-fix, 3.1), so the second import writes nothing at all: no object, no ref, no received pointer.
    assert!(
        changed.is_empty(),
        "an import of a tag and a branch that are already here writes nothing: {changed:?}"
    );

    // The same, as JSON.
    let json = import(&receiver, &archive, &["--adopt", "--format", "json"]);
    assert_eq!(json.status.code(), Some(0), "{}", text(&json));
    let landing = tag_landing(&String::from_utf8_lossy(&json.stdout));
    assert!(landing.already_here);
    assert_eq!(landing.landed_as, "tags/v1");
    assert_eq!(landing.class, "already-at-tip");
    assert!(!landing.adopted);
}

/// The first import of the archive adopts the tag: `already_here` is `false` there, and the line is the adopted one.
#[test]
fn a_tag_adopted_for_the_first_time_is_not_already_here() {
    let archive = archive_of(&sender("s4c-tag-first-sender"), "first");
    let receiver = receiver("s4c-tag-first");
    let json = import(&receiver, &archive, &["--adopt", "--format", "json"]);
    assert_eq!(json.status.code(), Some(0), "{}", text(&json));
    let landing = tag_landing(&String::from_utf8_lossy(&json.stdout));
    assert!(!landing.already_here);
    assert!(landing.adopted);
    assert_eq!(landing.landed_as, "tags/v1");
}

/// **A tag at another block is unchanged from 0.69.0:** the receiver's own `tags/v1` is not moved, the archive's tag lands as `remotes/tags/v1`, and the line says another block, not *already here*.
#[test]
fn a_tag_at_another_block_is_as_it_was() {
    let archive = archive_of(&sender("s4c-tag-other-sender"), "other");
    let receiver = receiver("s4c-tag-other");
    support::generation(&receiver, "heads/main", "mine.txt", b"mine\n", "mine");
    support::ok(
        &run(
            &receiver,
            &["tag", "create", "tags/v1", "--target", "heads/main"],
        ),
        "the receiver's own tag",
    );
    let out = import(&receiver, &archive, &["--adopt"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let line = said
        .lines()
        .find(|l| l.starts_with("tags/v1: "))
        .unwrap_or_else(|| panic!("{said}"));
    assert!(
        line.contains("landed as remotes/tags/v1")
            && line.contains("a local tag tags/v1 already exists and names another block")
            && !line.contains("already here"),
        "{line}"
    );
    assert!(holds_ref(&receiver, "remotes/tags/v1"));

    let json = import(&receiver, &archive, &["--adopt", "--format", "json"]);
    assert_eq!(json.status.code(), Some(0), "{}", text(&json));
    let landing = tag_landing(&String::from_utf8_lossy(&json.stdout));
    assert!(!landing.already_here);
    assert!(!landing.adopted);
    assert_eq!(landing.landed_as, "remotes/tags/v1");
}

/// A plain import (no `--adopt`) onto a tag that is held keeps the archive's copy as `remotes/tags/v1`, as it always did; it is not *already here*, because a plain import adopts nothing.
#[test]
fn a_plain_import_does_not_say_already_here() {
    let archive = archive_of(&sender("s4c-tag-plain-sender"), "plain");
    let receiver = receiver("s4c-tag-plain");
    assert_eq!(
        import(&receiver, &archive, &["--adopt"]).status.code(),
        Some(0)
    );
    let plain = import(&receiver, &archive, &[]);
    let said = text(&plain);
    assert_eq!(plain.status.code(), Some(0), "{said}");
    assert!(!said.contains("already here ("), "{said}");
    assert!(holds_ref(&receiver, "remotes/tags/v1"));
    // A later adopting import over that: the tag is still here, and the earlier copy stays.
    let again = import(&receiver, &archive, &["--adopt"]);
    let said = text(&again);
    assert_eq!(again.status.code(), Some(0), "{said}");
    assert!(said.contains("tags/v1: already here ("), "{said}");
    assert!(holds_ref(&receiver, "remotes/tags/v1"));
    assert_eq!(run(&receiver, &["verify"]).status.code(), Some(0));
}

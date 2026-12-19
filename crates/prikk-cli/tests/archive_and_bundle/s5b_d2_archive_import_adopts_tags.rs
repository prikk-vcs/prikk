//! 0.69.0 Series 5b, D2: **`archive import --adopt` of an archive whose repository holds a tag.** It was refused (*integrity error: RefState … is not a branch's, so its history is not judged
//! here*) and cut back, nothing kept, where the same archive without `--adopt` imported. The rule: a tag never makes the import refuse and is never called an integrity error; under `--adopt` a tag
//! lands as a local tag when its RefState and Tag object are signed by an adopted key and the history of the block it names passes the judgement a branch's does; otherwise it lands as received (as
//! without `--adopt`), and the report names it and says why. A damaged Tag object is refused as every damaged object is, before the first write.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn maintainer(command: &mut std::process::Command) -> &mut std::process::Command {
    command
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    maintainer(&mut support::prikk(repo))
        .args(args)
        .output()
        .unwrap()
}

/// A sender with `heads/main` of two generations and a tag `tags/v1` on its tip (message `marker`).
fn tagged_sender(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"two\n", "two");
    support::ok(
        &run(
            &repo,
            &[
                "tag",
                "create",
                "tags/v1",
                "--target",
                "heads/main",
                "-m",
                "ZZ-tag-marker-ZZ",
            ],
        ),
        "tag create",
    );
    repo
}

fn archive_of(repo: &Path, tag: &str) -> PathBuf {
    let file = std::env::temp_dir().join(format!("s5bd2-{tag}-{}.prepo", support::unique_suffix()));
    support::ok(
        &run(repo, &["archive", "export", file.to_str().unwrap()]),
        "archive export",
    );
    file
}

/// A fresh receiver that has adopted the fixed maintainer key (what `setup` leaves).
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

fn landing_line(said: &str, name: &str) -> String {
    said.lines()
        .find(|line| line.starts_with(&format!("{name}: ")))
        .unwrap_or_else(|| panic!("no line for {name}: {said}"))
        .to_string()
}

#[test]
fn a_tagged_repository_adopts_branch_and_tag_and_verifies() {
    let sender = tagged_sender("s5bd2-adopt-sender");
    let archive = archive_of(&sender, "adopt");
    let receiver = receiver("s5bd2-adopt-receiver");

    let output = import(&receiver, &archive, &["--adopt"]);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!said.contains("integrity error"), "{said}");
    assert_eq!(
        landing_line(&said, "heads/main"),
        "heads/main: adopted as a local branch"
    );
    assert_eq!(
        landing_line(&said, "tags/v1"),
        "tags/v1: adopted as a local tag"
    );

    let branches = text(&run(&receiver, &["branch", "list"]));
    assert!(branches.contains("heads/main"), "{branches}");
    let tags = text(&run(&receiver, &["tag", "list"]));
    assert!(
        tags.contains("tags/v1") && !tags.contains("no tags"),
        "{tags}"
    );
    assert!(!tags.contains("remotes/tags/v1"), "{tags}");
    for command in [["verify"].as_slice(), ["doctor"].as_slice()] {
        let checked = run(&receiver, command);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{}: {}",
            command[0],
            text(&checked)
        );
    }
    // The tag is the sender's: the same block the sender's tag names.
    let at_sender = text(&run(&sender, &["tag", "list"]));
    assert_eq!(
        tags.lines()
            .find(|l| l.contains("tags/v1"))
            .map(|l| l.split_whitespace().last().map(str::to_string)),
        at_sender
            .lines()
            .find(|l| l.contains("tags/v1"))
            .map(|l| l.split_whitespace().last().map(str::to_string)),
        "receiver: {tags} sender: {at_sender}"
    );
    // Without `--adopt` the same archive still lands the tag as received, as it always did.
    let plain = receiver_plain(&archive);
    assert_eq!(
        landing_line(&plain, "tags/v1"),
        "tags/v1: landed as remotes/tags/v1"
    );
}

fn receiver_plain(archive: &Path) -> String {
    let repo = receiver("s5bd2-plain-receiver");
    let output = import(&repo, archive, &[]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    text(&output)
}

/// `--format json`: `adopted`, `landed_as` and `remote_reason` of each landing.
#[test]
fn the_json_report_says_how_each_landed() {
    let sender = tagged_sender("s5bd2-json-sender");
    let archive = archive_of(&sender, "json");
    let receiver = receiver("s5bd2-json-receiver");
    let output = import(&receiver, &archive, &["--adopt", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let document = support::json::parse(&String::from_utf8_lossy(&output.stdout));
    let landings = document.get("landings").as_array();
    let by_name = |name: &str| {
        landings
            .iter()
            .find(|l| l.get("ref_name").as_str() == name)
            .unwrap_or_else(|| panic!("no landing {name}"))
    };
    for name in ["heads/main", "tags/v1"] {
        let landing = by_name(name);
        assert!(landing.get("adopted").as_bool(), "{name}");
        assert_eq!(landing.get("landed_as").as_str(), name);
        assert!(landing.get("remote_reason").is_null(), "{name}");
    }
}

/// A receiver that has adopted no key the archive is signed by: branch and tag both land as received, each named with its reason, `verify` 0, and the import did not fail.
#[test]
fn a_signer_that_is_not_adopted_lands_the_tag_as_received_and_names_it() {
    let sender = tagged_sender("s5bd2-stranger-sender");
    let archive = archive_of(&sender, "stranger");
    let receiver = support::unique_repo("s5bd2-stranger-receiver");
    support::init(&receiver);
    // It trusts a key of its own, not the sender's.
    let own = support::unique_repo("s5bd2-stranger-own-key");
    let key = support::new_key_by_route(
        &|args| support::prikk(&own).args(args).output().unwrap(),
        &own.join("own.seed"),
        &own.join("own.seed.key-id"),
        Some("maintainer"),
    );
    support::ok(
        &run(
            &receiver,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &key.id,
                "--public-key",
                &key.public,
            ],
        ),
        "adopt a key of its own",
    );
    let output = import(&receiver, &archive, &["--adopt"]);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!said.contains("integrity error"), "{said}");
    let line = landing_line(&said, "tags/v1");
    assert!(
        line.starts_with("tags/v1: landed as remotes/tags/v1 (not adopted -- ")
            && line.contains("MAINTAINER"),
        "{line}"
    );
    assert!(text(&run(&receiver, &["tag", "list"])).contains("no tags"));
    assert_eq!(run(&receiver, &["verify"]).status.code(), Some(0));
}

/// A tag whose block is outside the history this repository adopts: the tag is signed by an adopted key, the block it names was sealed by a key that is not adopted. The branch with that block lands as
/// received, and so does the tag; another tag, on the adopted branch, adopts in the same run.
#[test]
fn a_tag_on_a_block_outside_the_adopted_history_lands_as_received() {
    let sender = tagged_sender("s5bd2-outside-sender");
    // A second key the receiver will not adopt, and a branch whose block it sealed.
    let other = support::unique_repo("s5bd2-other-key");
    let seed = other.join("other.seed");
    let key = support::new_key_by_route(
        &|args| support::prikk(&other).args(args).output().unwrap(),
        &seed,
        &other.join("other.seed.key-id"),
        Some("maintainer"),
    );
    support::ok(
        &run(
            &sender,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &key.id,
                "--public-key",
                &key.public,
            ],
        ),
        "adopt the second key at the sender",
    );
    support::ok(
        &run(
            &sender,
            &["branch", "create", "heads/side", "--from", "heads/main"],
        ),
        "branch create",
    );
    std::fs::write(sender.join("side.txt"), "side\n").unwrap();
    support::ok(
        &support::commit(&sender, "heads/side", "side"),
        "commit on side",
    );
    let mut seal = support::prikk(&sender);
    seal.env("PRIKK_MAINTAINER_SEED_FILE", &key.seed)
        .env("PRIKK_MAINTAINER_KEY_ID", &key.id)
        .args(["seal", "--allow-no-audit", "--ref", "heads/side"]);
    support::ok(&seal.output().unwrap(), "seal on side by the second key");
    let log = text(&run(
        &sender,
        &[
            "log",
            "--ref",
            "heads/side",
            "--limit",
            "1",
            "--format",
            "json",
        ],
    ));
    let side_tip = {
        let document = support::json::parse(&log);
        document.get("blocks").as_array()[0]
            .get("block_id")
            .as_str()
            .to_string()
    };
    support::ok(
        &run(
            &sender,
            &["tag", "create", "tags/side", "--target", &side_tip],
        ),
        "tag on the block the second key sealed",
    );
    let archive = archive_of(&sender, "outside");
    let receiver = receiver("s5bd2-outside-receiver");

    let output = import(&receiver, &archive, &["--adopt"]);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!said.contains("integrity error"), "{said}");
    assert_eq!(
        landing_line(&said, "tags/v1"),
        "tags/v1: adopted as a local tag",
        "{said}"
    );
    let side = landing_line(&said, "tags/side");
    assert!(
        side.starts_with("tags/side: landed as remotes/tags/side (not adopted -- its history holds records this repository does not trust")
            && side.contains("PRIKK-TRUST-PUBLICATION-UNTRUSTED: block "),
        "{side}"
    );
    let tags = text(&run(&receiver, &["tag", "list"]));
    assert!(
        tags.contains("tags/v1") && !tags.contains(" tags/side"),
        "{tags}"
    );
    assert_eq!(run(&receiver, &["verify"]).status.code(), Some(0));
}

/// A damaged Tag object is refused as every damaged object is, **before the first write**: the store of the receiver is as it was, with and without `--adopt`.
#[test]
fn a_damaged_tag_object_is_refused_before_anything_is_written() {
    let sender = tagged_sender("s5bd2-damaged-sender");
    let archive = archive_of(&sender, "damaged");
    let mut bytes = std::fs::read(&archive).unwrap();
    let marker = b"ZZ-tag-marker-ZZ";
    let at = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .expect("the tag's message is in the archive");
    bytes[at] ^= 0x01;
    std::fs::write(&archive, &bytes).unwrap();
    for flags in [&["--adopt"][..], &[][..]] {
        let receiver = receiver("s5bd2-damaged-receiver");
        let before = support::store_bytes(&receiver);
        let output = import(&receiver, &archive, flags);
        let said = text(&output);
        assert_eq!(output.status.code(), Some(1), "{flags:?}: {said}");
        assert_eq!(
            support::store_bytes(&receiver),
            before,
            "{flags:?}: a refusal writes nothing: {said}"
        );
    }
}

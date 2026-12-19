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

/// 0.69.0 fix 3 (the external architect's reply 090, §5.2): **a tag kept as received because a local tag of its name exists says so as a tag, and names only commands that work.** The line called the local
/// tag a *local branch* and named `prikk merge`, which refuses every `tags/` ref (*ref namespace is reserved*). Where the local tag names the archive's block it says the tag is already here; where it names
/// another, that a tag is not moved or replaced. Every command the sentence names is run here, to its end.
#[test]
fn a_tag_kept_as_received_over_a_local_tag_is_named_as_a_tag_and_its_commands_work() {
    let sender = tagged_sender("fix3-tag-sender");
    let archive = archive_of(&sender, "fix3");

    // 1. The same archive twice: the tag the first run adopted is the local tag of the second, and names the archive's block.
    let receiver_a = receiver("fix3-tag-same");
    assert_eq!(
        import(&receiver_a, &archive, &["--adopt"]).status.code(),
        Some(0)
    );
    let again = import(&receiver_a, &archive, &["--adopt"]);
    let said = text(&again);
    assert_eq!(again.status.code(), Some(0), "{said}");
    let line = landing_line(&said, "tags/v1");
    assert!(
        line.contains("a local tag tags/v1 already names this block")
            && line.contains("the tag is already here and there is nothing to adopt")
            && line.contains("kept as remotes/tags/v1"),
        "{line}"
    );
    for wrong in ["local branch", "prikk merge", "new repository", "setup"] {
        assert!(!line.contains(wrong), "{wrong}: {line}");
    }
    // What it says is so: the local tag and the received copy name the same block, and `verify` is 0.
    let local = text(&run(&receiver_a, &["tag", "list"]));
    let local_block = local
        .lines()
        .find(|l| l.starts_with("tags/v1"))
        .and_then(|l| l.split_whitespace().last())
        .unwrap()
        .to_string();
    assert!(
        line.contains(&local_block),
        "the line names the block {local_block}: {line}"
    );
    let diff = run(
        &receiver_a,
        &["diff", "--from", "tags/v1", "--to", "remotes/tags/v1"],
    );
    assert_eq!(diff.status.code(), Some(0), "{}", text(&diff));
    assert!(text(&diff).contains("no differences"), "{}", text(&diff));
    assert_eq!(run(&receiver_a, &["verify"]).status.code(), Some(0));

    // 2. The receiver's own tags/v1 at another block: the tag is not moved, and the commands the line names work.
    let receiver_b = receiver("fix3-tag-other");
    support::generation(&receiver_b, "heads/main", "mine.txt", b"mine\n", "mine");
    support::ok(
        &run(
            &receiver_b,
            &["tag", "create", "tags/v1", "--target", "heads/main"],
        ),
        "the receiver's own tag",
    );
    let other = import(&receiver_b, &archive, &["--adopt"]);
    let said = text(&other);
    assert_eq!(other.status.code(), Some(0), "{said}");
    let line = landing_line(&said, "tags/v1");
    assert!(
        line.contains("a local tag tags/v1 already exists and names another block")
            && line.contains("a tag is not moved or replaced")
            && line.contains("landed as remotes/tags/v1"),
        "{line}"
    );
    for wrong in ["local branch", "prikk merge", "new repository", "setup"] {
        assert!(!line.contains(wrong), "{wrong}: {line}");
    }
    // Each command the line names, run as written.
    let diff = run(
        &receiver_b,
        &["diff", "--from", "tags/v1", "--to", "remotes/tags/v1"],
    );
    assert_eq!(diff.status.code(), Some(0), "{}", text(&diff));
    assert!(text(&diff).contains("remotes/tags/v1"), "{}", text(&diff));
    let log = run(&receiver_b, &["log", "--ref", "remotes/tags/v1"]);
    assert_eq!(log.status.code(), Some(0), "{}", text(&log));
    let out_dir =
        std::env::temp_dir().join(format!("fix3-tag-extract-{}", support::unique_suffix()));
    let extracted = run(
        &receiver_b,
        &[
            "extract",
            "--ref",
            "remotes/tags/v1",
            out_dir.to_str().unwrap(),
        ],
    );
    assert_eq!(extracted.status.code(), Some(0), "{}", text(&extracted));
    assert_eq!(std::fs::read(out_dir.join("b.txt")).unwrap(), b"two\n");
    // The branch's sentence is unchanged: a branch that exists still says branch and names `merge`.
    let branch_line = landing_line(&said, "heads/main");
    assert!(
        branch_line.contains("a local branch heads/main already exists")
            && branch_line.contains("prikk merge --allow-no-audit --into heads/main"),
        "{branch_line}"
    );
    assert_eq!(run(&receiver_b, &["verify"]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&out_dir);
}

/// 0.69.0 fix 3 (the external architect's reply 090, §2 item 5): **the note an import prints about `verify` is true in every state that prints it.** Two sentences, chosen by whether a maintainer key is
/// adopted here: with one, `verify` *still exits 0* (the received history is reported as not verified); with none, it *exits 1 while no maintainer key is adopted here*. Measured on both importers
/// (`archive import`, `bundle import`) in both states, each sentence against the exit `verify` then gives.
#[test]
fn the_import_note_about_verify_is_true_with_a_key_adopted_and_with_none() {
    let sender = tagged_sender("fix3-note-sender");
    let archive = archive_of(&sender, "note");
    let bundle =
        std::env::temp_dir().join(format!("fix3-note-{}.bundle", support::unique_suffix()));
    support::ok(
        &run(
            &sender,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    let own = support::unique_repo("fix3-note-own-key");
    let key = support::new_key_by_route(
        &|args| support::prikk(&own).args(args).output().unwrap(),
        &own.join("own.seed"),
        &own.join("own.seed.key-id"),
        Some("maintainer"),
    );
    for keyed in [false, true] {
        for via_bundle in [false, true] {
            let receiver = support::unique_repo("fix3-note-receiver");
            support::init(&receiver);
            if keyed {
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
            }
            let imported = if via_bundle {
                run(
                    &receiver,
                    &["bundle", "import", "--input", bundle.to_str().unwrap()],
                )
            } else {
                import(&receiver, &archive, &[])
            };
            let said = text(&imported);
            assert_eq!(imported.status.code(), Some(0), "{said}");
            let verify = run(&receiver, &["verify"]).status.code();
            let says_zero = said.contains("and still exits 0");
            let says_one =
                said.contains("`prikk verify` exits 1 while no maintainer key is adopted here");
            let which = format!("keyed={keyed} bundle={via_bundle}: verify {verify:?}: {said}");
            assert!(says_zero != says_one, "exactly one sentence: {which}");
            assert_eq!(says_zero, keyed, "{which}");
            assert_eq!(verify, Some(if says_zero { 0 } else { 1 }), "{which}");
            let _ = std::fs::remove_dir_all(&receiver);
        }
    }
}

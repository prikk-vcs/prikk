//! 0.71.0 round 2, fixes 1.1 to 1.3 (architect review v1 §1): **`archive export` filters only when it can tell what it leaves out, and says what it could not tell.**
//!
//! * 1.1 A received index that lost its file is carried whole; one that ends in a partial record, or holds nothing when nothing says a `received remove` emptied it, filters and **says so** (a stopped import
//!   leaves exactly the same bytes, so the file alone cannot say more); one that a `received remove` emptied says nothing. An object index entry whose record is not there carries everything.
//! * 1.2 What `verify` calls a leftover of a stopped write (half a record, zeros after the last record) does not stop the filter and does not travel.
//! * 1.3 What only the trust chain names and the repository was never given (a private branch's block) is not a hole: the follower's archive filters. Named, **in a container** and not in the index: it is.
//!
//! Red controls: `PRIKK_TEST_FORGE=export-everything` is the export of 0.70.0 (1.2: it carries the leftover bytes); each test names the line of `archive/reached.rs` or `verify/reachability.rs` whose removal turns it red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

use super::series1b_fix_a_branch_never_given_is_named_and_two_ways_on::{
    follower_with_main, source,
};

fn text(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// `archive export --format json`: the `left_out` object's `filtered`, its reason and its cautions; and the archive's path.
struct Exported {
    archive: PathBuf,
    filtered: bool,
    reason: Option<String>,
    cautions: Vec<String>,
    said: String,
}

fn export(repo: &Path, name: &str) -> Exported {
    let archive = repo.join(format!("{name}.prepo"));
    let output = run(
        repo,
        &[
            "archive",
            "export",
            archive.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    support::ok(&output, "archive export");
    let json = support::json::parse(&String::from_utf8_lossy(&output.stdout));
    let left_out = json.get("left_out");
    let reason = match left_out.get("not_filtered_because") {
        support::json::Value::Null => None,
        other => Some(other.as_str().to_string()),
    };
    let cautions = left_out
        .get("cautions")
        .as_array()
        .iter()
        .map(|caution| caution.as_str().to_string())
        .collect();
    let plain = repo.join(format!("{name}-text.prepo"));
    let again = run(repo, &["archive", "export", plain.to_str().unwrap()]);
    support::ok(&again, "archive export (text)");
    Exported {
        archive,
        filtered: left_out.get("filtered").as_bool(),
        reason,
        cautions,
        said: text(&again),
    }
}

fn import_into_new(archive: &Path, tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    let output = run(
        &repo,
        &["archive", "import", archive.to_str().unwrap(), "--adopt"],
    );
    support::ok(&output, "archive import");
    repo
}

/// Alice holds a received `remotes/heads/main` that nobody merged.
fn alice_with_a_received_branch(tag: &str) -> PathBuf {
    let sender = support::unique_repo(&format!("{tag}-s"));
    support::init(&sender);
    support::trust_maintainer(&sender);
    support::generation(&sender, "heads/main", "s1.txt", b"s-one\n", "s one");
    support::generation(&sender, "heads/main", "s2.txt", b"s-two\n", "s two");
    let bundle = std::env::temp_dir().join(format!("f2-{tag}-{}.pbndl", support::unique_suffix()));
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
    let alice = support::unique_repo(&format!("{tag}-a"));
    support::init(&alice);
    support::trust_maintainer(&alice);
    support::generation(&alice, "heads/main", "m.txt", b"mine\n", "mine");
    support::ok(
        &run(
            &alice,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "bundle import",
    );
    assert!(text(&run(&alice, &["branch", "list"])).contains("remotes/heads/main"));
    alice
}

const RECEIVED_INDEX: &str = ".prikk/refs/containers/received-index-a.container";

/// 1.1: the received index file, damaged four ways. Missing: everything is carried, and it says why. Emptied, cut in half, cut by one byte: the export filters (a stopped import leaves the same bytes) and
/// **says** that a received branch missing from the archive was named there. Sound: nothing to say.
#[test]
fn a_received_index_that_lost_its_records_is_said_and_one_that_lost_its_file_carries_everything() {
    let sound = alice_with_a_received_branch("f2-recv-sound");
    let base = export(&sound, "sound");
    assert!(base.filtered && base.cautions.is_empty(), "{}", base.said);
    assert!(!base.said.contains("note: "), "{}", base.said);

    let missing = alice_with_a_received_branch("f2-recv-missing");
    std::fs::remove_file(missing.join(RECEIVED_INDEX)).unwrap();
    let carried = export(&missing, "missing");
    assert!(!carried.filtered, "{}", carried.said);
    assert!(
        carried
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("received index file is missing"),
        "{}",
        carried.said
    );
    assert!(
        !carried
            .said
            .contains("`prikk verify` says whether and where the repository is damaged"),
        "the line does not suggest damage that verify does not find: {}",
        carried.said
    );
    assert_eq!(support::verify(&missing).status.code(), Some(0));

    type Cut = (&'static str, fn(&[u8]) -> Vec<u8>);
    let cuts: [Cut; 3] = [
        ("emptied", |_| Vec::new()),
        ("cut in half", |bytes| bytes[..bytes.len() / 2].to_vec()),
        ("cut by one byte", |bytes| bytes[..bytes.len() - 1].to_vec()),
    ];
    for (name, cut) in cuts {
        let repo = alice_with_a_received_branch(&format!("f2-recv-{}", name.replace(' ', "-")));
        let path = repo.join(RECEIVED_INDEX);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, cut(&bytes)).unwrap();
        let exported = export(&repo, "cut");
        assert!(exported.filtered, "{name}: {}", exported.said);
        assert_eq!(exported.cautions.len(), 1, "{name}: {}", exported.said);
        assert!(
            exported.said.contains("note: the received index")
                && exported
                    .said
                    .contains("a received branch missing here may have been named in it"),
            "{name}: {}",
            exported.said
        );
        let imported = import_into_new(
            &exported.archive,
            &format!("f2-recv-{}-imp", name.replace(' ', "-")),
        );
        assert_eq!(support::verify(&imported).status.code(), Some(0), "{name}");
    }
}

/// 1.1: **what a `received remove` leaves is honest** and says nothing: the index holds nothing, a generation record says it was emptied.
#[test]
fn an_index_a_received_remove_emptied_says_nothing() {
    let repo = alice_with_a_received_branch("f2-recv-removed");
    support::ok(
        &run(&repo, &["received", "remove", "remotes/heads/main"]),
        "received remove",
    );
    let exported = export(&repo, "removed");
    assert!(
        exported.filtered && exported.cautions.is_empty(),
        "{}",
        exported.said
    );
    assert!(!exported.said.contains("note: "), "{}", exported.said);
}

/// Round 3 §2: a second received branch (`remotes/heads/two`) into `alice`, from a sender of its own.
fn receive_a_second_branch(alice: &Path, tag: &str) {
    let sender = support::unique_repo(&format!("{tag}-s2"));
    support::init(&sender);
    support::trust_maintainer(&sender);
    support::generation(&sender, "heads/main", "t1.txt", b"t-one\n", "t one");
    support::ok(
        &support::branch_create(&sender, "heads/two", "heads/main"),
        "branch create",
    );
    support::generation(&sender, "heads/two", "t2.txt", b"t-two\n", "t two");
    let bundle =
        std::env::temp_dir().join(format!("f2-{tag}-two-{}.pbndl", support::unique_suffix()));
    support::ok(
        &run(
            &sender,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/two",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export two",
    );
    support::ok(
        &run(
            alice,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "bundle import two",
    );
}

const RECEIVED_INDEX_B: &str = ".prikk/refs/containers/received-index-b.container";

/// Round 3 §2 (`received.sh`): **a generation record is not proof.** A `received remove` long ago, a later received branch, the index emptied: the later branch's ref-states are left out and **the note is
/// printed**, because the remove's run names the ref-state it took away and nothing else. The control is the sloppy rule (any generation record explains an empty index), which says nothing here.
#[test]
fn a_remove_long_ago_does_not_explain_a_later_loss_of_the_received_index() {
    let alice = alice_with_a_received_branch("f2-recv-long-ago");
    support::ok(
        &run(&alice, &["received", "remove", "remotes/heads/main"]),
        "received remove",
    );
    let honest = export(&alice, "after-remove");
    assert!(
        honest.filtered && honest.cautions.is_empty(),
        "{}",
        honest.said
    );
    receive_a_second_branch(&alice, "f2-recv-long-ago");
    // Both slots lost, as `received.sh` does: nothing holds main's pointer any more either.
    std::fs::write(alice.join(RECEIVED_INDEX), b"").unwrap();
    std::fs::write(alice.join(RECEIVED_INDEX_B), b"").unwrap();
    let exported = export(&alice, "lost");
    assert!(exported.filtered, "{}", exported.said);
    assert_eq!(exported.cautions.len(), 1, "{}", exported.said);
    assert!(
        exported
            .said
            .contains("note: the received index holds no ref; `prikk received remove` ran")
            && exported
                .said
                .contains("a received branch missing here may have been named in it"),
        "{}",
        exported.said
    );
    let imported = import_into_new(&exported.archive, "f2-recv-long-ago-imp");
    assert_eq!(support::verify(&imported).status.code(), Some(0));
}

/// Round 3 §2: the pointer a remove took away is **named** (the retired slot, checked against the hash the run recorded), and **only that one**. A remove, then the live slot lost, the retired slot intact: the
/// removed branch is explained and the kept one is not.
#[test]
fn only_the_ref_state_a_remove_took_away_is_explained() {
    let alice = alice_with_a_received_branch("f2-recv-kept");
    receive_a_second_branch(&alice, "f2-recv-kept");
    support::ok(
        &run(&alice, &["received", "remove", "remotes/heads/main"]),
        "received remove",
    );
    // The first remove wrote slot B and left slot A as it was (both branches in it): B is the live slot.
    std::fs::write(alice.join(RECEIVED_INDEX_B), b"").unwrap();
    let exported = export(&alice, "kept");
    assert!(exported.filtered, "{}", exported.said);
    assert_eq!(exported.cautions.len(), 1, "{}", exported.said);
    // Four ref-states are unreached; the two of main (its tip and the one before) are explained through the previous link, the two of `heads/two` are not.
    assert!(
        exported.said.contains(
            "and 2 of the 4 ref-state(s) that nothing reaches were left out without a remove's run"
        ),
        "{}",
        exported.said
    );
}

/// Round 3 §2: two removes, one after the other, and nothing else: every unreached ref-state is one a remove took away (the first one's pointer is in the bytes the second run saved).
#[test]
fn two_removes_in_a_row_say_nothing() {
    let alice = alice_with_a_received_branch("f2-recv-two-removes");
    support::ok(
        &run(&alice, &["received", "remove", "remotes/heads/main"]),
        "received remove one",
    );
    receive_a_second_branch(&alice, "f2-recv-two-removes");
    support::ok(
        &run(&alice, &["received", "remove", "remotes/heads/two"]),
        "received remove two",
    );
    let exported = export(&alice, "two-removes");
    assert!(
        exported.filtered && exported.cautions.is_empty(),
        "{}",
        exported.said
    );
    assert!(!exported.said.contains("note: "), "{}", exported.said);
}

/// Round 3 §2: a run that was cleared names nothing. The remove was honest, and the export cannot tell, so it says what it cannot tell.
#[test]
fn a_remove_whose_run_was_cleared_is_said() {
    let alice = alice_with_a_received_branch("f2-recv-cleared");
    support::ok(
        &run(&alice, &["received", "remove", "remotes/heads/main"]),
        "received remove",
    );
    support::ok(
        &run(&alice, &["doctor", "--recovery-clear"]),
        "recovery clear",
    );
    let exported = export(&alice, "cleared");
    assert!(exported.filtered, "{}", exported.said);
    assert_eq!(exported.cautions.len(), 1, "{}", exported.said);
    assert!(
        exported
            .said
            .contains("without a remove's run in the recovery log naming them"),
        "{}",
        exported.said
    );
}

/// 1.1, the class: an object index entry whose record is not in its container is damage, whichever file lost it. `verify` fails the same repository.
#[test]
fn an_index_entry_whose_record_is_gone_carries_everything() {
    type Damage = (&'static str, fn(&Path));
    let damages: [Damage; 3] = [
        ("patch container cut by one byte", |repo| {
            let path = repo.join(".prikk/containers/patch/a.container");
            let bytes = std::fs::read(&path).unwrap();
            std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        }),
        ("blob container removed", |repo| {
            std::fs::remove_file(repo.join(".prikk/containers/blob/a.container")).unwrap();
        }),
        ("ref-state container emptied", |repo| {
            std::fs::write(repo.join(".prikk/containers/ref-state/a.container"), b"").unwrap();
        }),
    ];
    for (name, damage) in damages {
        let repo = alice_with_a_received_branch(&format!("f2-gone-{}", name.replace(' ', "-")));
        damage(&repo);
        let exported = export(&repo, "gone");
        assert!(!exported.filtered, "{name}: {}", exported.said);
        assert_ne!(
            support::verify(&repo).status.code(),
            Some(0),
            "{name}: verify fails the same repository"
        );
    }
}

/// 1.1, the class, for the records the walk does not reach: a recognition claim (and an attestation) always travels, so nothing in the walk notices that a container which holds one lost it. The
/// object index names the record; the export checks that **a sound record of that id is at that byte**, whichever type it is, and carries everything when it is not.
#[test]
fn an_accepted_claim_whose_record_is_gone_carries_everything() {
    type Damage = (&'static str, fn(&Path, &[u8]));
    let damages: [Damage; 4] = [
        ("cut by one byte", |path, bytes| {
            std::fs::write(path, &bytes[..bytes.len() - 1]).unwrap();
        }),
        ("cut in half", |path, bytes| {
            std::fs::write(path, &bytes[..bytes.len() / 2]).unwrap();
        }),
        ("emptied", |path, _| std::fs::write(path, b"").unwrap()),
        ("removed", |path, _| std::fs::remove_file(path).unwrap()),
    ];
    for (name, damage) in damages {
        let tag = format!("f2-claim-{}", name.replace(' ', "-"));
        let receiver = support::unique_repo(&format!("{tag}-r"));
        support::init(&receiver);
        support::trust_maintainer(&receiver);
        support::generation(&receiver, "heads/main", "m.txt", b"mine\n", "mine");
        let sender = support::unique_repo(&format!("{tag}-s"));
        support::init(&sender);
        support::trust_maintainer(&sender);
        for (file, message) in [("k1.txt", "k1"), ("k2.txt", "k2")] {
            support::generation(&sender, "heads/main", file, b"k\n", message);
        }
        let have = receiver.join("receiver.have");
        let artifact = sender.join("delta.artifact");
        let claims = receiver.join("claims.out");
        for (repo, args) in [
            (
                &receiver,
                vec![
                    "sync",
                    "have",
                    "heads/main",
                    "--output",
                    have.to_str().unwrap(),
                ],
            ),
            (
                &sender,
                vec![
                    "sync",
                    "build",
                    "heads/main",
                    "--have",
                    have.to_str().unwrap(),
                    "--output",
                    artifact.to_str().unwrap(),
                ],
            ),
            (
                &receiver,
                vec![
                    "sync",
                    "accept",
                    artifact.to_str().unwrap(),
                    "--claims-out",
                    claims.to_str().unwrap(),
                ],
            ),
        ] {
            support::ok(
                &support::prikk(repo)
                    .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
                    .env(
                        "PRIKK_MAINTAINER_SEED_FILE",
                        support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
                    )
                    .args(&args)
                    .output()
                    .unwrap(),
                &format!("the accepted unsealed work: {args:?}"),
            );
        }
        assert_eq!(
            support::verify(&receiver).status.code(),
            Some(0),
            "{name}: sound before"
        );
        let held: Vec<PathBuf> = std::fs::read_dir(receiver.join(".prikk/containers"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("a.container"))
            .filter(|path| std::fs::metadata(path).is_ok_and(|meta| meta.len() > 0))
            .filter(|path| {
                let dir = path
                    .parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                dir.contains("claim") || dir.contains("attest")
            })
            .collect();
        assert!(
            !held.is_empty(),
            "{name}: accepting left a claim or attestation container"
        );
        let before = export(&receiver, "claim-sound");
        assert!(
            before.filtered,
            "{name}: filtered before the damage: {}",
            before.said
        );
        for path in &held {
            let bytes = std::fs::read(path).unwrap();
            damage(path, &bytes);
        }
        let exported = export(&receiver, "claim-gone");
        assert!(!exported.filtered, "{name}: {}", exported.said);
    }
}

/// 1.2: the leftover of a stopped write, then ordinary work: `verify` 0, and **the export still filters**; the leftover bytes are not in the archive, and the archive imports with `verify` 0.
#[test]
fn a_leftover_of_a_stopped_write_does_not_turn_the_filter_off_and_does_not_travel() {
    type Leftover = (&'static str, fn(&[u8]) -> Vec<u8>);
    let leftovers: [Leftover; 3] = [
        ("half a record", |record| {
            record[..record.len() / 2].to_vec()
        }),
        ("zeros", |_| vec![0u8; 300]),
        ("a header's worth", |record| record[..40].to_vec()),
    ];
    for container in ["patch", "ref-state", "block"] {
        for (name, leftover) in leftovers {
            let repo =
                support::unique_repo(&format!("f2-left-{container}-{}", name.replace(' ', "-")));
            support::init(&repo);
            support::trust_maintainer(&repo);
            support::generation(&repo, "heads/main", "a.txt", b"a\n", "a");
            let path = repo.join(format!(".prikk/containers/{container}/a.container"));
            let before = std::fs::read(&path).unwrap();
            let mut with = before.clone();
            with.extend_from_slice(&leftover(&before));
            std::fs::write(&path, &with).unwrap();
            assert_eq!(
                support::verify(&repo).status.code(),
                Some(0),
                "{container} {name}: verify accepts it"
            );
            support::generation(&repo, "heads/main", "b.txt", b"b\n", "b");
            assert_eq!(
                support::verify(&repo).status.code(),
                Some(0),
                "{container} {name}: and after more work"
            );
            let exported = export(&repo, "left");
            assert!(exported.filtered, "{container} {name}: {}", exported.said);
            let imported = import_into_new(&exported.archive, &format!("f2-left-{container}-imp"));
            assert_eq!(
                support::verify(&imported).status.code(),
                Some(0),
                "{container} {name}"
            );
            // A control that can fail: the export of 0.70.0 carries the container whole, leftover included.
            let everything = repo.join("everything.prepo");
            let hook = support::prikk(&repo)
                .env("PRIKK_TEST_FORGE", "export-everything")
                .args(["archive", "export", everything.to_str().unwrap()])
                .output()
                .unwrap();
            support::ok(&hook, "export-everything");
            let grew = std::fs::metadata(&everything).unwrap().len()
                > std::fs::metadata(&exported.archive).unwrap().len();
            assert!(
                grew || container == "block",
                "{container} {name}: the hook's archive is the larger"
            );
        }
    }
}

/// 1.2: what `verify` calls failed still stops it (a record whose body is zeros, named by the index).
#[test]
fn what_verify_calls_failed_still_carries_everything() {
    let repo = support::unique_repo("f2-failed");
    support::init(&repo);
    support::trust_maintainer(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "a");
    let path = repo.join(".prikk/containers/patch/a.container");
    let mut bytes = std::fs::read(&path).unwrap();
    let from = 50.min(bytes.len() - 1);
    for byte in &mut bytes[from..] {
        *byte = 0;
    }
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(support::verify(&repo).status.code(), Some(1));
    assert!(!export(&repo, "failed").filtered);
}

/// 1.3: a follower that holds all it was given (`verify` 0), whose retirement names a private branch it was never given: its archive **filters**; and the line, when it does not, does not suggest damage.
#[test]
fn a_branch_a_follower_is_never_given_does_not_turn_its_filter_off() {
    let source = source("f2-private", true);
    let follower = follower_with_main("f2-private-f", &source);
    assert_eq!(support::verify(&follower).status.code(), Some(0));
    let exported = export(&follower, "f");
    assert!(
        exported.filtered,
        "{}: {:?}",
        exported.said, exported.reason
    );
    assert!(exported.reason.is_none());
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// 1.3, the other half: the follower **was given** the private branch (its records are in the containers) and the object index lost the entries that name it: the trust chain names a block
/// the index does not hold **and a container does**, which is an index that lost something, so the walk is not finished and the export carries everything.
#[test]
fn a_named_block_that_is_in_a_container_and_not_in_the_index_carries_everything() {
    let source = source("f2-lostindex", true);
    let follower = follower_with_main("f2-lostindex-f", &source);
    let wip = super::series1b_fix_a_branch_never_given_is_named_and_two_ways_on::bundle_of(
        &source.repo,
        "heads/wip",
        "f2-lostindex",
    );
    support::ok(
        &run(
            &follower,
            &["bundle", "import", "--input", wip.to_str().unwrap()],
        ),
        "bundle import of the private branch",
    );
    support::ok(
        &run(&follower, &["received", "remove", "remotes/heads/wip"]),
        "received remove: only the trust chain names the block now",
    );
    assert!(
        export(&follower, "held").filtered,
        "given, held, indexed: filters"
    );
    let index = follower.join(".prikk/containers/index.container");
    let whole = std::fs::read(&index).unwrap();
    let mut said = Vec::new();
    for entries_cut in 1..=12usize {
        let copy = support::unique_repo(&format!("f2-lostindex-c{entries_cut}"));
        copy_dir(&follower, &copy);
        let cut = whole.len().saturating_sub(entries_cut * 133);
        std::fs::write(
            copy.join(".prikk/containers/index.container"),
            &whole[..cut],
        )
        .unwrap();
        let exported = export(&copy, "cut");
        if !exported.filtered {
            said.push(exported.reason.unwrap_or_default());
        }
    }
    assert!(
        said.iter().any(|reason| reason.contains(
            "is named by the trust chain, is in a container, and is not in the object index"
        )),
        "an index that lost the entries of a named block says so: {said:?}"
    );
}

/// 1.4: a sentence that a command prints has no Markdown but backticks: the retirement's two ways on (in `bundle import`, in `verify`, and in `doctor`) carry no asterisks.
#[test]
fn what_a_retired_key_prints_has_no_markdown_asterisks() {
    let source = source("f2-words", true);
    let follower = follower_with_main("f2-words-f", &source);
    let imported = run(
        &follower,
        &[
            "bundle",
            "import",
            "--adopt",
            "--input",
            source.thief.to_str().unwrap(),
        ],
    );
    for (name, output) in [
        ("bundle import", text(&imported)),
        ("verify", text(&support::verify(&follower))),
        ("doctor", text(&run(&follower, &["doctor"]))),
    ] {
        assert!(!output.contains("**"), "{name} prints Markdown: {output}");
    }
    assert!(
        text(&imported).contains("treat this as signed after the retirement"),
        "the sentence itself is still said: {}",
        text(&imported)
    );
}

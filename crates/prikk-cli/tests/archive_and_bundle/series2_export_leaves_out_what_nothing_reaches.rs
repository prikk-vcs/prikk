//! 0.71.0 Series 2 (RFC 155 R1 as amended 2026-12-24): **`archive export` leaves out what nothing reaches**, by `verify`'s own walk, and says so.
//!
//! Controls (each red without the change: the hook `PRIKK_TEST_FORGE=export-everything` is the export of 0.70.0):
//! 1. Alice takes a commit back (`uncommit`): the marker of its content is in **no file** of her archive, the forge's store and archive, or Bob's store; every `verify` is 0.
//! 2. Alice received another repository's history and removed it (`received remove`); the same, and the same for a removed received **tag with a message**.
//! 3. A repository with nothing unreached: the archive is the archive the export-everything hook writes, byte for byte, and prints no `left out` line.
//! 4. A damaged store: the export carries everything, byte for byte what the hook writes, and says that it did not filter.
//! 5. Accepted work not yet sealed is carried and the line says how many and names `prikk sync pending`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

const MARKER: &str = "PASSWORD-TAKEN-BACK-7f3a";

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

fn export_to(repo: &Path, name: &str, everything: bool, json: bool) -> (PathBuf, String) {
    let archive = repo.join(format!("{name}.prepo"));
    let mut command = support::prikk(repo);
    if everything {
        command.env("PRIKK_TEST_FORGE", "export-everything");
    }
    command.args(["archive", "export", archive.to_str().unwrap()]);
    if json {
        command.args(["--format", "json"]);
    }
    let output = command.output().unwrap();
    support::ok(&output, "archive export");
    (archive, text(&output))
}

/// How many files under `path` (a file or a directory) hold `marker`.
fn files_holding(path: &Path, marker: &str) -> usize {
    if path.is_file() {
        return usize::from(
            std::fs::read(path)
                .unwrap()
                .windows(marker.len())
                .any(|window| window == marker.as_bytes()),
        );
    }
    std::fs::read_dir(path)
        .unwrap()
        .map(|entry| files_holding(&entry.unwrap().path(), marker))
        .sum()
}

fn number(value: &support::json::Value) -> u64 {
    match value {
        support::json::Value::Number(text) => text.parse().unwrap(),
        other => panic!("expected a number, got {other:?}"),
    }
}

/// `tag create`, signed by the fixed maintainer key.
fn tag_create(repo: &Path, message: &str) {
    support::ok(
        &support::prikk(repo)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args([
                "tag",
                "create",
                "tags/v1",
                "--target",
                "heads/main",
                "-m",
                message,
            ])
            .output()
            .unwrap(),
        "tag create",
    );
}

fn fresh(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

fn import_adopt(repo: &Path, archive: &Path) {
    support::ok(
        &run(
            repo,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
        ),
        "archive import --adopt",
    );
}

/// The forge imports Alice's archive and exports its own; Bob imports that. The marker is in none of the files, and every verify is 0.
fn forge_and_bob_hold_no_marker(tag: &str, archive: &Path) {
    let forge = fresh(&format!("{tag}-forge"));
    import_adopt(&forge, archive);
    assert_eq!(
        support::verify(&forge).status.code(),
        Some(0),
        "forge verify"
    );
    assert_eq!(
        files_holding(&forge.join(".prikk"), MARKER),
        0,
        "the forge's store"
    );
    let (forge_archive, _) = export_to(&forge, "forge", false, false);
    assert_eq!(
        files_holding(&forge_archive, MARKER),
        0,
        "the forge's archive"
    );
    let bob = fresh(&format!("{tag}-bob"));
    import_adopt(&bob, &forge_archive);
    assert_eq!(support::verify(&bob).status.code(), Some(0), "bob verify");
    assert_eq!(files_holding(&bob.join(".prikk"), MARKER), 0, "Bob's store");
}

fn queued_patch_id(repo: &Path) -> String {
    let status = run(repo, &["status", "--format", "json"]);
    let json = support::json::parse(&String::from_utf8_lossy(&status.stdout));
    json.get("queue").get("patches").as_array()[0]
        .get("patch_id")
        .as_str()
        .to_string()
}

#[test]
fn alice_takes_a_commit_back_and_the_marker_is_in_no_file_after_the_export() {
    let alice = fresh("s2-alice");
    support::generation(&alice, "heads/main", "a.txt", b"one\n", "one");
    std::fs::write(alice.join("secret.txt"), format!("password={MARKER}\n")).unwrap();
    support::ok(&support::commit(&alice, "heads/main", "oops"), "commit");
    let id = queued_patch_id(&alice);
    support::ok(&run(&alice, &["uncommit", &id]), "uncommit");
    std::fs::remove_file(alice.join("secret.txt")).unwrap();
    assert!(
        files_holding(&alice.join(".prikk"), MARKER) >= 1,
        "the fixture: the content stays in Alice's store ({})",
        text(&run(&alice, &["verify"]))
    );

    let (archive, said) = export_to(&alice, "alice", false, false);
    assert_eq!(
        files_holding(&archive, MARKER),
        0,
        "Alice's archive: {said}"
    );
    assert!(
        said.contains("left out: ") && said.contains("object(s) that nothing reaches"),
        "the export says what it left out: {said}"
    );
    assert!(said.contains("`prikk verify` lists them"), "{said}");
    assert_eq!(
        support::prikk(&alice)
            .args(["archive", "verify", archive.to_str().unwrap()])
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    forge_and_bob_hold_no_marker("s2-alice", &archive);

    // Red control: the export of 0.70.0 carries it.
    let (everything, said) = export_to(&alice, "alice-everything", true, false);
    assert!(
        files_holding(&everything, MARKER) >= 1,
        "without the change the marker travels: {said}"
    );
}

/// A sender's history with the marker in its second commit and a tag with a message, delivered to Alice, who then removes what she received.
fn alice_received_and_removed(tag: &str) -> PathBuf {
    let sender = fresh(&format!("{tag}-sender"));
    support::generation(&sender, "heads/main", "s1.txt", b"s-one\n", "s one");
    tag_create(&sender, &format!("release note {MARKER}"));
    support::generation(&sender, "heads/main", "s2.txt", MARKER.as_bytes(), "s two");
    let bundle = |name: &str, reference: &str| {
        let path = std::env::temp_dir().join(format!(
            "s2-{tag}-{name}-{}.pbndl",
            support::unique_suffix()
        ));
        support::ok(
            &run(
                &sender,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    reference,
                    "--output",
                    path.to_str().unwrap(),
                ],
            ),
            "bundle export",
        );
        path
    };
    let main = bundle("main", "heads/main");
    let tag_bundle = bundle("tag", "tags/v1");
    let alice = fresh(&format!("{tag}-alice"));
    support::generation(&alice, "heads/main", "m.txt", b"mine\n", "mine");
    for path in [&main, &tag_bundle] {
        support::ok(
            &run(
                &alice,
                &["bundle", "import", "--input", path.to_str().unwrap()],
            ),
            "bundle import",
        );
    }
    let branches = text(&run(&alice, &["branch", "list"]));
    for reference in ["remotes/tags/v1", "remotes/heads/main"] {
        assert!(branches.contains(reference), "received: {branches}");
        support::ok(
            &run(&alice, &["received", "remove", reference]),
            "received remove",
        );
    }
    alice
}

#[test]
fn alice_removes_what_she_received_and_the_marker_and_the_tag_message_are_in_no_file() {
    let alice = alice_received_and_removed("s2-recv");
    assert!(
        files_holding(&alice.join(".prikk"), MARKER) >= 1,
        "the fixture: what she received stays in her store"
    );
    let verify = text(&run(&alice, &["verify"]));
    assert!(verify.contains("unreached content: "), "{verify}");
    assert!(
        verify.contains("tag(s)"),
        "verify counts the removed received tag now (0.71.0): {verify}"
    );
    let (archive, said) = export_to(&alice, "alice", false, true);
    assert_eq!(files_holding(&archive, MARKER), 0, "{said}");
    let json = support::json::parse(&said);
    let left_out = json.get("left_out");
    assert!(left_out.get("filtered").as_bool(), "{said}");
    assert!(number(left_out.get("total")) >= 9, "{said}");
    assert_eq!(number(left_out.get("by_kind").get("tag")), 1, "{said}");
    forge_and_bob_hold_no_marker("s2-recv", &archive);
    // Red control.
    let (everything, _) = export_to(&alice, "alice-everything", true, false);
    assert!(files_holding(&everything, MARKER) >= 1);
}

#[test]
fn a_repository_with_nothing_unreached_writes_what_0_70_0_wrote_and_prints_no_left_out_line() {
    let repo = fresh("s2-identity");
    for index in 0..5 {
        support::generation(
            &repo,
            "heads/main",
            &format!("f{index}.txt"),
            format!("file {index}\n").as_bytes(),
            &format!("c{index}"),
        );
    }
    tag_create(&repo, "one");
    let (filtered, said) = export_to(&repo, "a", false, false);
    let (everything, _) = export_to(&repo, "b", true, false);
    assert_eq!(
        std::fs::read(&filtered).unwrap(),
        std::fs::read(&everything).unwrap(),
        "byte for byte"
    );
    assert!(!said.contains("left out"), "nothing to say: {said}");
    assert!(!said.contains("not filtered"), "{said}");
    let (_, json) = export_to(&repo, "c", false, true);
    let json = support::json::parse(&json);
    assert!(json.get("left_out").get("filtered").as_bool());
    assert_eq!(number(json.get("left_out").get("total")), 0);
    assert_eq!(
        number(json.get("left_out").get("accepted_unsealed_patches")),
        0
    );
}

/// Every damage of a store: the walk cannot be finished or the pointers disagree with the log, so the export is the one the hook writes, and says it did not filter.
#[test]
fn a_damaged_store_is_carried_whole_and_the_export_says_it_did_not_filter() {
    let build = |tag: &str| {
        let repo = fresh(tag);
        for index in 0..4 {
            support::generation(
                &repo,
                "heads/main",
                &format!("f{index}.txt"),
                format!("file {index}\n").as_bytes(),
                &format!("c{index}"),
            );
        }
        std::fs::write(repo.join("gone.txt"), format!("{MARKER}\n")).unwrap();
        support::ok(&support::commit(&repo, "heads/main", "oops"), "commit");
        let id = queued_patch_id(&repo);
        support::ok(&run(&repo, &["uncommit", &id]), "uncommit");
        repo
    };
    type Damage = (&'static str, fn(&Path));
    let damages: [Damage; 5] = [
        ("pointer removed", |repo| {
            std::fs::remove_file(repo.join(".prikk/refs/containers/pointer-index-a.container"))
                .unwrap();
        }),
        ("index removed", |repo| {
            std::fs::remove_file(repo.join(".prikk/containers/index.container")).unwrap();
        }),
        ("block container emptied", |repo| {
            std::fs::write(repo.join(".prikk/containers/block/a.container"), b"").unwrap();
        }),
        ("block container torn", |repo| {
            let path = repo.join(".prikk/containers/block/a.container");
            let bytes = std::fs::read(&path).unwrap();
            std::fs::write(&path, &bytes[..bytes.len() - 20]).unwrap();
        }),
        ("ref-state byte flipped", |repo| {
            let path = repo.join(".prikk/containers/ref-state/a.container");
            let mut bytes = std::fs::read(&path).unwrap();
            let middle = bytes.len() - 30;
            bytes[middle] ^= 0xff;
            std::fs::write(&path, &bytes).unwrap();
        }),
    ];
    // The undamaged one filters, and holds the marker nowhere in its archive.
    let whole = build("s2-damage-ok");
    let (archive, _) = export_to(&whole, "ok", false, false);
    assert_eq!(files_holding(&archive, MARKER), 0);
    for (name, damage) in damages {
        let repo = build(&format!("s2-damage-{}", name.replace(' ', "-")));
        damage(&repo);
        let (filtered, said) = export_to(&repo, "d", false, false);
        let (everything, _) = export_to(&repo, "e", true, false);
        assert_eq!(
            std::fs::read(&filtered).unwrap(),
            std::fs::read(&everything).unwrap(),
            "{name}: nothing is left out of a damaged store"
        );
        assert!(said.contains("not filtered: "), "{name}: {said}");
        assert!(
            said.contains("carries everything the repository holds"),
            "{name}: {said}"
        );
        assert!(said.contains("may be in it"), "{name}: {said}");
        let (_, json) = export_to(&repo, "j", false, true);
        let json = support::json::parse(&json);
        assert!(!json.get("left_out").get("filtered").as_bool(), "{name}");
        assert_eq!(number(json.get("left_out").get("total")), 0, "{name}");
    }
}

/// **What a record of the trust chain names is reached.** The follower holds the trust record of a repository that retired K at a point, and received that repository's `heads/main`; it then removes
/// the received ref. Without the trust roots every block of that history is unreached (and would be left out of an archive); with them the block the point names, and what it reaches, is reached.
#[test]
fn what_a_retirement_names_stays_reached_when_the_ref_that_held_it_is_removed() {
    use super::series1b_fix_a_branch_never_given_is_named_and_two_ways_on::{
        bundle_of, source, tip_of,
    };
    let source = source("s2-trust", false);
    let point_block = tip_of(&source.repo, "heads/main");
    let follower = support::unique_repo("s2-trust-f");
    support::init(&follower);
    support::ok(
        &run(
            &follower,
            &["trust", "import", source.trust_record.to_str().unwrap()],
        ),
        "trust import",
    );
    let bundle = bundle_of(&source.repo, "heads/main", "s2-trust");
    support::ok(
        &run(
            &follower,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "bundle import",
    );
    support::ok(
        &run(&follower, &["received", "remove", "remotes/heads/main"]),
        "received remove",
    );
    let verify = run(&follower, &["verify", "--format", "json"]);
    let json = support::json::parse(&String::from_utf8_lossy(&verify.stdout));
    let unreached: Vec<String> = json
        .get("unreached_objects")
        .as_array()
        .iter()
        .map(|object| object.get("object_id").as_str().to_string())
        .collect();
    assert!(
        !unreached.contains(&point_block),
        "the block the retirement's point names is reached ({} unreached)",
        unreached.len()
    );
    let (archive, said) = export_to(&follower, "f", false, true);
    let said = support::json::parse(&said);
    assert_eq!(
        number(said.get("left_out").get("total")),
        unreached.len() as u64,
        "the export leaves out what verify lists, no more"
    );
    assert!(std::fs::metadata(&archive).unwrap().len() > 0);
}

//! 0.73.0 step 1, part 2: `prikk received adopt remotes/heads/<branch>` **is the decision of `bundle import --adopt`, over history that is already here**, without the bundle or archive file.
//!
//! A plain `bundle import` stores none of the sender's ref-log records (*ref-log records: N carried, none stored*), so the branch is published under **this** repository's own key, the route a bundle
//! without records takes. Each test names the change that turns it red: *same decision* is `adopt_received_branch` deciding anything of its own, *sentences* is `as_said_for_received_adopt` returning its
//! input, *before the first write* is the key being asked for after the lock, and *pointer* is `settle_received_pointer` not running.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::series4_two_machines_meet_again::{D_KEY, L_KEY, Machine, text};
use crate::support;
use std::collections::BTreeMap;
use std::path::PathBuf;

const RECEIVED: &str = "remotes/heads/main";
const ADOPT: [&str; 3] = ["received", "adopt", RECEIVED];

/// `l` worked once and `d` (its own key adopted, `l`'s not) holds that as a received pointer, by a plain import of a bundle.
fn received_here(tag: &str, with_records: bool) -> (Machine, Machine) {
    let l = Machine::new(&format!("{tag}-l"), L_KEY, &[L_KEY, D_KEY]);
    let d = Machine::new(&format!("{tag}-d"), D_KEY, &[D_KEY]);
    l.work("a.txt");
    let bundle = l.export(&format!("{tag}-0"), with_records);
    let said = d.take(&bundle, &[]);
    support::ok(&said, "d takes the delivery as received");
    assert!(
        text(&said).contains("received remotes/heads/main"),
        "{}",
        text(&said)
    );
    (l, d)
}

fn adopted_branch_exists(d: &Machine) -> bool {
    text(&d.run(&["branch", "list"])).contains("heads/main")
        && !text(&d.run(&["branch", "list"])).contains("* remotes/")
        && d.repo.join("a.txt").exists()
}

fn json_keys(document: &str) -> Vec<String> {
    document
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix('"')
                .and_then(|rest| rest.split_once("\": "))
                .map(|(key, _)| key.to_string())
        })
        .collect()
}

/// **Day one: no key trusted.** The command refuses, writes nothing, and names itself as the one command that follows `trust maintainer add`; the import's *run the import again* is not what it says.
/// **Day two:** after the key, the one command adopts, removes the pointer, and `verify` passes.
#[test]
fn no_key_then_the_key_then_adopt() {
    let (_l, d) = received_here("p2-days-1", true);
    let before = d.store();
    let refused = d.run(&ADOPT);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    assert!(said.contains("has not adopted that key"), "{said}");
    assert!(
        said.contains("then run `prikk received adopt remotes/heads/main`"),
        "sentences: the way on is this command, not the import again: {said}"
    );
    assert!(
        !said.contains("import again") && !said.contains("this bundle"),
        "{said}"
    );
    assert_eq!(d.store(), before, "a refusal writes nothing");
    assert!(!d.repo.join("a.txt").exists());

    d.adopt(L_KEY);
    let adopted = d.run(&ADOPT);
    support::ok(&adopted, "adopt, after the key");
    let said = text(&adopted);
    assert!(
        said.contains("heads/main: adopted as a local branch"),
        "{said}"
    );
    assert!(
        said.contains("published under this repository's own maintainer key"),
        "{said}"
    );
    assert!(
        said.contains("removed the received pointer remotes/heads/main"),
        "pointer: {said}"
    );
    assert!(adopted_branch_exists(&d), "{said}");
    // §3.4: the class and the chain are fixed values here, and *already at tip* beside *adopted* misleads: the text leaves them out (the JSON keeps the fields).
    assert!(
        !said.contains("class:") && !said.contains("ref state chain:"),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(d.repo.join("a.txt")).unwrap(),
        "a.txt\n"
    );
    d.verify_ok("verify after the adoption");
    // The pointer is gone, so the same command has nothing to adopt, and says what is wrong.
    let again = d.run(&ADOPT);
    assert_eq!(again.status.code(), Some(1));
    assert!(
        text(&again).contains("no received ref named remotes/heads/main"),
        "{}",
        text(&again)
    );
    // And the branch works: a commit and a seal here.
    d.work("b.txt");
    d.verify_ok("verify after work on the adopted branch");
}

/// **Files changed here.** The refusal is `--adopt`'s own, with the id `--adopt` gives it; restored, the same command adopts and advances the branch.
#[test]
fn changed_files_then_restored_then_adopt() {
    let build = |tag: &str| {
        let (l, d) = received_here(tag, false);
        d.adopt(L_KEY);
        support::ok(&d.run(&ADOPT), "the first adoption");
        l.work("b.txt");
        let second = l.export(&format!("{tag}-1"), false);
        (l, d, second)
    };
    let (_l, d, second) = build("p2-days-2");
    support::ok(
        &d.take(&second, &[]),
        "d takes the second delivery as received",
    );
    std::fs::write(d.repo.join("a.txt"), "mine\n").unwrap();
    let before = d.store();
    let refused = d.run(&ADOPT);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    assert!(
        said.contains("the worktree is not clean against heads/main"),
        "{said}"
    );
    assert!(said.contains("a.txt (modified)"), "{said}");
    assert_eq!(d.store(), before, "a refusal writes nothing");
    assert_eq!(
        std::fs::read_to_string(d.repo.join("a.txt")).unwrap(),
        "mine\n"
    );

    // The reason is the one the import gives for the same state, word for word: the import lands the delivery as received and says it, this command has nothing to land beside and refuses.
    let (_l2, d2, second2) = build("p2-days-2-parity");
    support::ok(
        &d2.take(&second2, &[]),
        "d2 takes the second delivery as received",
    );
    std::fs::write(d2.repo.join("a.txt"), "mine\n").unwrap();
    let imported = d2.run(&[
        "bundle",
        "import",
        "--input",
        second2.to_str().unwrap(),
        "--adopt",
    ]);
    let import_reason = text(&imported)
        .lines()
        .find_map(|line| line.strip_prefix("not adopted: "))
        .unwrap_or_else(|| panic!("the import gave no reason: {}", text(&imported)))
        .to_string();
    assert!(
        said.contains(&import_reason),
        "same decision, same reason:\n{import_reason}\n{said}"
    );

    std::fs::write(d.repo.join("a.txt"), "a.txt\n").unwrap();
    let adopted = d.run(&ADOPT);
    support::ok(&adopted, "adopt, after the files are restored");
    let said = text(&adopted);
    assert!(
        said.contains("heads/main: advanced by 1 state, published with your own key"),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(d.repo.join("b.txt")).unwrap(),
        "b.txt\n"
    );
    d.verify_ok("verify after the advance");
}

/// **Grown apart.** After a `commit` here the two have grown apart: the answer is `merge`, with the command that works, and the history stays where it is.
#[test]
fn grown_apart_then_merge() {
    let (l, d) = received_here("p2-days-3", false);
    d.adopt(L_KEY);
    support::ok(&d.run(&ADOPT), "the first adoption");
    l.work("b.txt");
    let second = l.export("p2-days-3-1", false);
    support::ok(
        &d.take(&second, &[]),
        "d takes the second delivery as received",
    );
    d.work("c.txt");
    let before = d.store();
    let refused = d.run(&ADOPT);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    assert!(said.contains("both advanced from RefState"), "{said}");
    assert!(
        said.contains("the received branch (RefState") && !said.contains("this bundle ("),
        "sentences: {said}"
    );
    let merge = "prikk merge --allow-no-audit --into heads/main --from remotes/heads/main";
    assert!(
        said.contains(merge),
        "the answer is merge, said as a command: {said}"
    );
    assert_eq!(d.store(), before, "a refusal writes nothing");
    // The command it names is the one that works.
    support::ok(&d.merge_received(), "the merge it names");
    d.verify_ok("verify after the merge");
    assert!(d.repo.join("b.txt").exists() && d.repo.join("c.txt").exists());
}

/// **No usable key here: a refusal before the first write**, naming the import of a bundle made with `--with-ref-log` and `prikk setup`.
#[test]
fn a_repository_with_no_key_is_refused_before_the_first_write() {
    let (_l, d) = received_here("p2-keyless", true);
    d.adopt(L_KEY);
    let before = d.store();
    let refused = d.keyless(&ADOPT);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    assert!(
        said.contains("prikk bundle import --input <file> --adopt"),
        "{said}"
    );
    assert!(
        said.contains("prikk bundle export --with-ref-log"),
        "{said}"
    );
    assert!(said.contains(&key_route()), "{said}");
    assert_eq!(d.store(), before, "before the first write");
    assert!(!d.repo.join("a.txt").exists());
}

/// What the command lands, against `bundle import --adopt` of the same history **without records**: the same branch, files and blocks; the ref log signed here in both.
#[test]
fn it_lands_what_the_import_without_records_lands() {
    let l = Machine::new("p2-same-l", L_KEY, &[L_KEY, D_KEY]);
    l.work("a.txt");
    l.work("b.txt");
    let bundle = l.export("p2-same-0", false);
    let by_import = Machine::new("p2-same-i", D_KEY, &[L_KEY, D_KEY]);
    let by_command = Machine::new("p2-same-c", D_KEY, &[L_KEY, D_KEY]);
    support::ok(
        &by_import.take(&bundle, &["--adopt"]),
        "the import with --adopt",
    );
    support::ok(&by_command.take(&bundle, &[]), "the plain import");
    support::ok(&by_command.run(&ADOPT), "received adopt");
    let relative = |m: &Machine| -> BTreeMap<PathBuf, Vec<u8>> {
        m.store()
            .into_iter()
            .map(|(path, bytes)| (path.strip_prefix(&m.repo).unwrap().to_path_buf(), bytes))
            .collect()
    };
    let names = |m: &Machine| -> Vec<PathBuf> { relative(m).keys().cloned().collect() };
    assert_eq!(
        names(&by_import),
        names(&by_command),
        "the same files hold the store"
    );
    let differing = |a: &Machine, b: &Machine| -> Vec<PathBuf> {
        let (a, b) = (relative(a), relative(b));
        a.iter()
            .filter(|(path, bytes)| b.get(*path) != Some(*bytes))
            .map(|(path, _)| path.clone())
            .collect()
    };
    // **Byte for byte**: every object, the ref log and the pointer index are the same bytes. What differs is the trace of the pointer this command removes and the import never wrote: the received index with
    // its generation file, and the recovery log's record of the removal. **Paths are compared as paths** (built by `join`), never as printed text with a `/` literal: Windows prints `\`.
    let expected: Vec<PathBuf> = [
        [".prikk", "recovery", "log"].iter().collect::<PathBuf>(),
        [".prikk", "refs", "containers", "received-index-a.container"]
            .iter()
            .collect(),
        [
            ".prikk",
            "refs",
            "containers",
            "received-index-generation.log",
        ]
        .iter()
        .collect(),
    ]
    .into();
    assert_eq!(differing(&by_import, &by_command), expected);
    assert_eq!(by_import.files(), by_command.files());
    assert_eq!(by_import.block(), by_command.block());
    assert_eq!(by_import.state(), by_command.state());
    for machine in [&by_import, &by_command] {
        machine.verify_ok("verify");
        assert!(text(&machine.run(&["branch", "list"])).contains("heads/main"));
    }
}

fn ref_log_bytes(machine: &Machine) -> Vec<u8> {
    ["log-a.container", "log-b.container"]
        .iter()
        .flat_map(|name| {
            std::fs::read(machine.repo.join(".prikk/refs/containers").join(name))
                .unwrap_or_default()
        })
        .collect()
}

fn names_key(bytes: &[u8], key: &str) -> bool {
    bytes
        .windows(key.len())
        .any(|window| window == key.as_bytes())
}

/// With records: the import republishes the sender's own records; the command cannot (a plain import stored none) and signs here. The tip, the blocks and the files are the same.
#[test]
fn with_records_the_tip_and_files_are_the_same_and_the_ref_log_is_signed_here() {
    let l = Machine::new("p2-rec-l", L_KEY, &[L_KEY, D_KEY]);
    l.work("a.txt");
    l.work("b.txt");
    let bundle = l.export("p2-rec-0", true);
    let by_import = Machine::new("p2-rec-i", D_KEY, &[L_KEY, D_KEY]);
    let by_command = Machine::new("p2-rec-c", D_KEY, &[L_KEY, D_KEY]);
    support::ok(
        &by_import.take(&bundle, &["--adopt"]),
        "the import with --adopt",
    );
    support::ok(
        &by_command.take(&bundle, &[]),
        "the plain import (the records are not stored)",
    );
    support::ok(&by_command.run(&ADOPT), "received adopt");
    assert_eq!(by_import.state(), by_command.state());
    assert_eq!(by_import.block(), by_command.block());
    assert_eq!(by_import.files(), by_command.files());
    let (imported, commanded) = (ref_log_bytes(&by_import), ref_log_bytes(&by_command));
    assert!(
        names_key(&imported, L_KEY) && !names_key(&imported, D_KEY),
        "the import republished the sender's records"
    );
    assert!(
        names_key(&commanded, D_KEY) && !names_key(&commanded, L_KEY),
        "the command signed the ref log here"
    );
    by_command.verify_ok("verify");
}

/// After `received adopt` the sender's next bundle, with records and without, advances the branch.
#[test]
fn the_senders_next_bundle_advances_the_branch() {
    for with_records in [false, true] {
        let tag = format!("p2-next-{with_records}");
        let (l, d) = received_here(&tag, with_records);
        d.adopt(L_KEY);
        support::ok(&d.run(&ADOPT), "received adopt");
        l.work("n.txt");
        let next = l.export(&format!("{tag}-1"), with_records);
        let taken = d.take(&next, &["--adopt"]);
        support::ok(&taken, "the sender's next bundle");
        let said = text(&taken);
        assert!(
            said.contains("heads/main: advanced by 1 state"),
            "records {with_records}: {said}"
        );
        assert!(d.repo.join("n.txt").exists());
        d.verify_ok("verify");
    }
}

/// `--format json` is the import's: the same document, the same fields, and a refusal is `refusal-v1`.
#[test]
fn json_is_the_imports_shape() {
    let l = Machine::new("p2-json-l", L_KEY, &[L_KEY, D_KEY]);
    l.work("a.txt");
    let bundle = l.export("p2-json-0", false);
    let by_import = Machine::new("p2-json-i", D_KEY, &[L_KEY, D_KEY]);
    let by_command = Machine::new("p2-json-c", D_KEY, &[L_KEY, D_KEY]);
    let imported = by_import.take(&bundle, &["--adopt", "--format", "json"]);
    support::ok(&imported, "import json");
    support::ok(&by_command.take(&bundle, &[]), "plain import");
    let commanded = by_command.run(&["received", "adopt", RECEIVED, "--format", "json"]);
    support::ok(&commanded, "received adopt json");
    let (imported, commanded) = (
        String::from_utf8_lossy(&imported.stdout).to_string(),
        String::from_utf8_lossy(&commanded.stdout).to_string(),
    );
    assert!(
        commanded.contains("\"schema_version\": \"bundle-import-report-v1\""),
        "{commanded}"
    );
    assert_eq!(
        json_keys(&commanded),
        json_keys(&imported),
        "the import's fields"
    );
    assert!(
        commanded.contains("\"adopted\": true")
            && commanded.contains("\"published_with\": \"own-key\""),
        "{commanded}"
    );
    assert!(
        commanded.contains("\"removed_received_pointer\": \""),
        "{commanded}"
    );

    let (_l2, refused) = received_here("p2-json-refused", false);
    let said = refused.run(&["received", "adopt", RECEIVED, "--format", "json"]);
    assert_eq!(said.status.code(), Some(1));
    let said = String::from_utf8_lossy(&said.stdout).to_string();
    assert!(
        said.contains("\"schema_version\": \"refusal-v1\""),
        "{said}"
    );
    // One command, one name (round 4 review §3.5): every refusal of `received adopt` is `received-adopt`, as `bundle import` prints `bundle-import`.
    assert!(said.contains("\"command\": \"received-adopt\""), "{said}");
}

/// Only a received branch is adopted, and only one that is here.
#[test]
fn only_a_received_branch_that_is_here() {
    let (_l, d) = received_here("p2-names", false);
    d.adopt(L_KEY);
    let before = d.store();
    for (name, wanted) in [
        ("heads/main", "takes a received branch"),
        ("remotes/tags/v1", "takes a received branch"),
        (
            "remotes/heads/nope",
            "no received ref named remotes/heads/nope",
        ),
    ] {
        let said = d.run(&["received", "adopt", name]);
        assert_eq!(said.status.code(), Some(1), "{name}");
        assert!(text(&said).contains(wanted), "{name}: {}", text(&said));
    }
    assert_eq!(d.store(), before);
    let usage = d.run(&["received", "adopt"]);
    assert_eq!(usage.status.code(), Some(2), "{}", text(&usage));
}

/// **Queued work for the ref**: the import's refusal, said with this command where they sent the reader back to the import, and with nothing written.
#[test]
fn queued_work_for_the_ref_says_this_command() {
    let (l, d) = received_here("p2-closed", false);
    d.adopt(L_KEY);
    support::ok(&d.run(&ADOPT), "the first adoption");
    l.work("b.txt");
    support::ok(
        &d.take(&l.export("p2-closed-1", false), &[]),
        "d takes the second delivery as received",
    );

    std::fs::write(d.repo.join("q.txt"), "q\n").unwrap();
    support::ok(
        &d.run(&["commit", "--ref", "heads/main", "-m", "queued"]),
        "queued work",
    );
    let before = d.store();
    let queued = text(&d.run(&ADOPT));
    assert!(
        queued.contains("holds unsealed work for heads/main"),
        "{queued}"
    );
    assert!(
        queued.contains("the history is kept as remotes/heads/main"),
        "{queued}"
    );
    assert_eq!(d.store(), before);
}

/// **Closed, then reopened** (round 4 review §3.2): the branch was adopted from the sender's records, the next delivery came plain, the branch was closed. After the reopen the command advances it, and **the notes
/// agree**: the one that says the pointer is removed is not beside one that says no pointer is written.
#[test]
fn closed_then_reopened_says_one_thing_of_the_pointer() {
    let l = Machine::new("p2-reopen-l", L_KEY, &[L_KEY, D_KEY]);
    let d = Machine::new("p2-reopen-d", D_KEY, &[L_KEY, D_KEY]);
    l.work("a.txt");
    support::ok(
        &d.take(&l.export("p2-reopen-0", true), &["--adopt"]),
        "d adopts the first delivery",
    );
    l.work("b.txt");
    support::ok(
        &d.take(&l.export("p2-reopen-1", true), &[]),
        "d takes the second as received",
    );
    for args in [
        &["branch", "create", "heads/other", "--from", "heads/main"][..],
        &["branch", "switch", "heads/other"][..],
        &["branch", "close", "heads/main"][..],
    ] {
        support::ok(&d.run(args), "close heads/main");
    }
    let before = d.store();
    let closed = d.run(&ADOPT);
    assert_eq!(closed.status.code(), Some(1));
    let said = text(&closed);
    assert!(said.contains("heads/main is closed here"), "{said}");
    assert!(
        said.contains("`prikk branch reopen heads/main` opens it, then run `prikk received adopt remotes/heads/main` again"),
        "sentences: {said}"
    );
    assert!(!said.contains("this import"), "{said}");
    assert_eq!(d.store(), before);
    support::ok(&d.run(&["branch", "reopen", "heads/main"]), "reopen");
    let reopened = d.run(&ADOPT);
    support::ok(&reopened, "adopt, after the reopen");
    let said = text(&reopened);
    assert!(
        said.contains("removed the received pointer remotes/heads/main"),
        "{said}"
    );
    assert!(!said.contains("no pointer under"), "{said}");
    assert!(
        !said.contains("this bundle") && !said.contains("this import"),
        "{said}"
    );
    d.verify_ok("verify");
}

/// The words of the key route on this platform, from the program's own function (Unix: `prikk key generate --out <path> --role maintainer`; Windows: `prikk key generate`, where `--out` is refused by design).
fn key_route() -> String {
    prikk_store::new_key_command(prikk_store::NewKeyRole::Maintainer)
}

/// What a person with no key does with the sentence: makes the key by the route of this platform (`support::new_key_by_route`: `key generate --out <path> --role maintainer` on Unix; on Windows `key generate`, then the seed and its
/// key id saved by hand where the output says), then the `trust maintainer add` line it prints, then the command again with the seed where it was made. Returns the output of that command.
fn follow_the_key_sentence(d: &Machine, again: &[&str], tag: &str) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("p2-{tag}-{}", support::unique_suffix()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("maintainer.seed");
    let key = support::new_key_by_route(
        &|args| support::prikk(&d.repo).args(args).output().unwrap(),
        &path,
        &dir.join("maintainer.seed.key-id"),
        Some("maintainer"),
    );
    let (key_id, public_key) = (key.id, key.public);
    support::ok(
        &d.run(&[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &key_id,
            "--public-key",
            &public_key,
        ]),
        "the trust line it printed",
    );
    support::prikk(&d.repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &path)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(again)
        .output()
        .unwrap()
}

/// **The sentence of a repository with no key names commands that work** (round 4 review §3.1): `prikk setup` is refused in a repository that exists, so the sentence says the key route of the platform and the `trust maintainer add` line it prints. Both commands that say it are followed to a published branch. Perturbation: the old sentence (`prikk setup`) fails the first assertion of each.
#[test]
fn the_commands_of_the_no_key_sentence_end_in_a_published_branch() {
    // `received adopt`
    let (_l, d) = received_here("p2-keysentence-received", false);
    d.adopt(L_KEY);
    let refused = d.keyless(&ADOPT);
    let said = text(&refused);
    assert!(said.contains(&key_route()), "{said}");
    assert!(
        said.contains("prikk trust maintainer add --key-id <id> --public-key <hex>"),
        "{said}"
    );
    assert!(!said.contains("prikk setup"), "{said}");
    let adopted = follow_the_key_sentence(&d, &ADOPT, "received");
    support::ok(&adopted, "received adopt, after the sentence");
    assert!(
        text(&adopted).contains("heads/main: adopted as a local branch"),
        "{}",
        text(&adopted)
    );
    d.verify_ok("verify");

    // `bundle import --adopt` of a bundle without records
    let l = Machine::new("p2-keysentence-import-l", L_KEY, &[L_KEY, D_KEY]);
    l.work("a.txt");
    let bundle = l.export("p2-keysentence-import", false);
    let d = Machine::new("p2-keysentence-import-d", D_KEY, &[L_KEY]);
    let refused = d.keyless(&[
        "bundle",
        "import",
        "--input",
        bundle.to_str().unwrap(),
        "--adopt",
    ]);
    let said = text(&refused);
    assert!(said.contains(&key_route()), "{said}");
    assert!(!said.contains("prikk setup"), "{said}");
    let adopted = follow_the_key_sentence(
        &d,
        &[
            "bundle",
            "import",
            "--input",
            bundle.to_str().unwrap(),
            "--adopt",
        ],
        "import",
    );
    support::ok(&adopted, "bundle import --adopt, after the sentence");
    assert!(d.repo.join("a.txt").exists());
    d.verify_ok("verify");
}

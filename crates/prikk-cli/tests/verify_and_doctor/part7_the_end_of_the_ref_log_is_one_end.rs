//! 0.73.0 step 1, part 7: **the end of the ref log is one end, whoever left it.**
//!
//! Before: a publication refused over a leftover *at the end of the ref log* only when the leftover was the publishing ref's own, and the repair it named (`prikk doctor
//! --repair-tails`) refused beside a pointer that leads the log. A command that publishes a branch wrote its record behind another's leftover, and `verify` then failed
//! over a repository that had verified. Now: where this branch's pointer leads the log, the publication saves what follows the last sound record in the recovery log,
//! cuts it, and writes the whole record; anywhere else it refuses naming `prikk doctor --repair-tails`; an importer asks, for each branch it will move, before its first
//! write; the append to the received index makes the tail check itself; `archive export` refuses a ref log with damage inside; and `verify` and `doctor` name no command that
//! refuses where they stand.
//!
//! **What is run here, on the binary:** the three importers over every state of the ref log the architect's probes walked (`cases`); every writing command over a torn tail on
//! every appended file (`sweep`), with the list of writers checked against the command list so that a new writer without a row fails; the archive export over a log with
//! damage inside and the way it names; the words `verify` and `doctor` print beside a stopped publication, each command they name run.
//!
//! **Perturb (each was removed at its place, and a test here went red; see the round's report):** the rule in `publish_body`; the importers' early `ensure_ref_may_move_*`; the
//! received index's own tail check and the archive import's check before its first write; the archive export's refusal; the doctor advice and the `verify` line that stopped
//! naming `--repair-tails`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LOG: &str = ".prikk/refs/containers/log-a.container";

/// A `prikk` command with the fixed maintainer and author keys at hand (a seed is a file, never the environment itself).
fn prikk(repo: &Path) -> Command {
    let mut cmd = support::prikk(repo);
    cmd.env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        );
    cmd
}

/// A `prikk` command with **no key**: the repository the handoff calls one with no key (it holds the maintainer's public key, never the seed).
fn prikk_without_a_key(repo: &Path) -> Command {
    support::prikk(repo)
}

fn run(repo: &Path, args: &[&str]) -> Output {
    prikk(repo).args(args).output().unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn verify_code(repo: &Path) -> i32 {
    code(&support::verify(repo))
}

fn len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |meta| meta.len())
}

fn append(path: &Path, bytes: &[u8]) {
    use std::io::Write as _;
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

fn truncate(path: &Path, to: u64) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(to)
        .unwrap();
}

fn copy_of(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    support::copy_dir_recursive(from, to);
}

/// Every command a message names in backticks, `prikk ...` without placeholders, in the order the message names them.
fn named_commands(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (index, piece) in text.split('`').enumerate() {
        if index % 2 == 1
            && piece.starts_with("prikk ")
            && !piece.contains('<')
            && !piece.contains('…')
        {
            // `prikk ref complete heads/x` (it signs: ...) names the command up to the first parenthesis; a quoted option list stays whole.
            found.push(piece.trim().to_string());
        }
    }
    found
}

fn words(command: &str) -> Vec<&str> {
    command.split_whitespace().skip(1).collect()
}

/// The commands a refusal or a `verify` names that mend a ref log: `doctor --repair-tails` and `ref complete <ref>`.
fn mending_commands(text: &str) -> Vec<String> {
    named_commands(text)
        .into_iter()
        .filter(|command| {
            command.starts_with("prikk doctor --repair-tails")
                || command.starts_with("prikk ref complete heads/")
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Bundle,
    Records,
    Archive,
}

/// The source repository (two new branches, `heads/x` and `heads/y`, and what carries them) and the destination the imports run into.
struct Fixture {
    root: PathBuf,
    dst: PathBuf,
    files: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let root = support::unique_repo(tag);
        let src = root.join("src");
        let files = root.join("files");
        let dst = root.join("dst");
        for dir in [&src, &files, &dst] {
            std::fs::create_dir_all(dir).unwrap();
        }
        support::init(&src);
        support::generation(&src, "heads/main", "a.txt", b"1\n", "one");
        for branch in ["heads/x", "heads/y"] {
            support::ok(
                &support::branch_create(&src, branch, "heads/main"),
                "branch create",
            );
        }
        for (branch, name) in [("heads/x", "x"), ("heads/y", "y")] {
            for (suffix, extra) in [("", None), ("r", Some("--with-ref-log"))] {
                let file = files.join(format!("{name}{suffix}.b"));
                let mut args = vec![
                    "bundle",
                    "export",
                    "--ref",
                    branch,
                    "--output",
                    file.to_str().unwrap(),
                ];
                args.extend(extra);
                support::ok(&run(&src, &args), "bundle export");
            }
        }
        support::ok(
            &run(
                &src,
                &["archive", "export", files.join("s.a").to_str().unwrap()],
            ),
            "archive export",
        );
        support::init(&dst);
        support::trust_maintainer(&dst);
        support::generation(&dst, "heads/main", "w.txt", b"w\n", "w");
        Self { root, dst, files }
    }

    fn import(&self, kind: Kind, repo: &Path, branch: &str) -> Output {
        let name = branch.trim_start_matches("heads/");
        match kind {
            Kind::Bundle => run(
                repo,
                &[
                    "bundle",
                    "import",
                    "--input",
                    self.files.join(format!("{name}.b")).to_str().unwrap(),
                    "--adopt",
                ],
            ),
            Kind::Records => run(
                repo,
                &[
                    "bundle",
                    "import",
                    "--input",
                    self.files.join(format!("{name}r.b")).to_str().unwrap(),
                    "--adopt",
                ],
            ),
            Kind::Archive => run(
                repo,
                &[
                    "archive",
                    "import",
                    self.files.join("s.a").to_str().unwrap(),
                    "--adopt",
                ],
            ),
        }
    }

    /// A copy of the destination in the named state of its ref log.
    fn state(&self, kind: Kind, state: &str) -> PathBuf {
        let t = self.root.join(format!("t-{kind:?}-{state}"));
        copy_of(&self.dst, &t);
        let log = t.join(LOG);
        let first = |n: usize| std::fs::read(&log).unwrap()[..n].to_vec();
        match state {
            "sound" => {}
            "foreign12" => append(&log, &first(12)),
            "foreign60" => append(&log, &first(60)),
            "zeros" => append(&log, &[0_u8; 40]),
            other => {
                let (branch, rest) = match other.strip_prefix("own") {
                    Some(rest) => ("heads/x", rest),
                    None => ("heads/y", other.strip_prefix("other").unwrap()),
                };
                let before = len(&log);
                support::ok(
                    &self.import(kind, &t, branch),
                    "the import that is cut short",
                );
                let after = len(&log);
                match rest {
                    "zeros" => {
                        truncate(&log, before);
                        append(&log, &[0_u8; 40]);
                    }
                    "alien" => {
                        truncate(&log, before + 90);
                        let mut bytes = std::fs::read(&log).unwrap();
                        let at = usize::try_from(before).unwrap() + 60;
                        bytes[at..at + 4].copy_from_slice(b"zzzz");
                        std::fs::write(&log, bytes).unwrap();
                    }
                    "m1" => truncate(&log, after - 1),
                    digits => truncate(&log, before + digits.parse::<u64>().unwrap()),
                }
            }
        }
        t
    }
}

enum Expect {
    /// The import works at once.
    Imports,
    /// The import goes on over a stopped adoption of its own branch, because the bundle carries the record the pointer leads with: it finishes the publication.
    Finishes,
    /// The import refuses, writes nothing, and the command it names mends the log.
    Refuses,
}

/// One state: the import, what it refuses with, the command it names run, the import again -- to the end, where `verify` is 0, `heads/x` is there, and a commit and a seal work.
fn walk(fx: &Fixture, kind: Kind, state: &str, expect: &Expect) {
    let t = fx.state(kind, state);
    let label = format!("[{kind:?}] {state}");
    let verify_before = verify_code(&t);
    let store_before = support::store_bytes_but_the_caches(&t);
    let mut output = fx.import(kind, &t, "heads/x");
    match expect {
        Expect::Imports => {
            assert_eq!(code(&output), 0, "{label}: {}", said(&output));
            assert_eq!(verify_before, 0, "{label}");
        }
        Expect::Finishes => {
            assert_eq!(code(&output), 0, "{label}: {}", said(&output));
            assert_ne!(
                verify_before, 0,
                "{label}: the leftover was not a stopped publication"
            );
        }
        Expect::Refuses => {
            assert_ne!(
                code(&output),
                0,
                "{label}: the import went on over a leftover"
            );
            assert_eq!(
                support::store_bytes_but_the_caches(&t),
                store_before,
                "{label}: a refused import wrote"
            );
            let mut rounds = 0;
            while code(&output) != 0 {
                rounds += 1;
                assert!(
                    rounds <= 4,
                    "{label}: no way out after four commands: {}",
                    said(&output)
                );
                // The refusal names the command, or says `run prikk verify` and verify names it.
                let mut named = mending_commands(&said(&output));
                if named.is_empty() {
                    named = mending_commands(&said(&support::verify(&t)));
                }
                let command = named.first().unwrap_or_else(|| {
                    panic!("{label}: the refusal names no command: {}", said(&output))
                });
                let mended = run(&t, &words(command));
                assert_eq!(
                    code(&mended),
                    0,
                    "{label}: `{command}` is named and refuses: {}",
                    said(&mended)
                );
                output = fx.import(kind, &t, "heads/x");
            }
        }
    }
    assert_eq!(verify_code(&t), 0, "{label}: verify after the way out");
    assert!(
        said(&run(&t, &["branch", "list"])).contains("heads/x"),
        "{label}: heads/x is not there"
    );
    std::fs::write(t.join("q.txt"), "q\n").unwrap();
    support::ok(
        &support::commit(&t, "heads/main", "q"),
        &format!("{label}: commit"),
    );
    support::ok(&support::seal(&t, "heads/main"), &format!("{label}: seal"));
    assert_eq!(verify_code(&t), 0, "{label}: verify after commit and seal");
    let _ = std::fs::remove_dir_all(&t);
}

const STATES: [(&str, bool); 15] = [
    ("sound", false),
    ("foreign12", true),
    ("foreign60", true),
    ("zeros", true),
    ("own0", true),
    ("own12", true),
    ("own60", true),
    ("ownm1", true),
    ("ownzeros", true),
    ("ownalien", true),
    ("other0", true),
    ("other12", true),
    ("other60", true),
    ("otherm1", true),
    ("otherzeros", true),
];

fn cases(kind: Kind) {
    let fx = Fixture::new(&format!("part7-cases-{kind:?}"));
    for (state, refuses) in STATES {
        // An archive carries every branch, so the states of "another branch's own stopped import" are the same states: the architect's matrix leaves them out.
        if kind == Kind::Archive
            && (state.starts_with("other") || state == "ownzeros" || state == "ownalien")
        {
            continue;
        }
        let expect = match (kind, refuses, state.starts_with("own")) {
            (_, false, _) => Expect::Imports,
            (Kind::Records, true, true) => Expect::Finishes,
            _ => Expect::Refuses,
        };
        walk(&fx, kind, state, &expect);
    }
    let _ = std::fs::remove_dir_all(&fx.root);
}

#[test]
fn bundle_import_adopt_over_every_state_of_the_ref_log() {
    cases(Kind::Bundle);
}

#[test]
fn bundle_import_adopt_with_the_records_over_every_state_of_the_ref_log() {
    cases(Kind::Records);
}

#[test]
fn archive_import_adopt_over_every_state_of_the_ref_log() {
    cases(Kind::Archive);
}

/// `bundle preview --adopt` shares the importer's decision: over another branch's stopped adoption it says the adoption would be refused, as the import does.
#[test]
fn bundle_preview_adopt_says_what_the_import_would_refuse() {
    let fx = Fixture::new("part7-preview");
    let t = fx.state(Kind::Bundle, "other12");
    let bundle = fx.files.join("x.b");
    let preview = run(
        &t,
        &[
            "bundle",
            "preview",
            "--input",
            bundle.to_str().unwrap(),
            "--adopt",
        ],
    );
    let text = said(&preview);
    assert!(
        text.contains("would refuse: adoption-refused")
            && text.contains("prikk ref complete heads/y"),
        "the preview does not say the adoption is refused, naming the way:\n{text}"
    );
    let import = fx.import(Kind::Bundle, &t, "heads/x");
    assert_ne!(code(&import), 0);
    let _ = std::fs::remove_dir_all(&fx.root);
}

/// No key: the maintainer's public key is adopted, the seed is not at hand. A delivery that carries the sender's own records is adopted without signing. **Over the leftover of its
/// own stopped adoption it goes on at once** (exit 0, `verify` 0, the branch there), whatever the leftover is: nothing, 12 bytes, one byte less than the record, zeros. Over
/// another branch's leftover it refuses and writes nothing; the other branch's delivery finishes that one, and then this one goes on: each exit 0.
#[test]
fn a_repository_with_no_key_goes_on_after_a_stopped_adoption_of_records() {
    let fx = Fixture::new("part7-nokey");
    let import_without_a_key = |repo: &Path, branch: &str| {
        let name = branch.trim_start_matches("heads/");
        prikk_without_a_key(repo)
            .args([
                "bundle",
                "import",
                "--input",
                fx.files.join(format!("{name}r.b")).to_str().unwrap(),
                "--adopt",
            ])
            .output()
            .unwrap()
    };
    for state in ["own0", "own12", "ownm1", "ownzeros"] {
        let t = fx.state(Kind::Records, state);
        let output = import_without_a_key(&t, "heads/x");
        assert_eq!(code(&output), 0, "{state}: {}", said(&output));
        assert_eq!(verify_code(&t), 0, "{state}: verify after the import");
        assert!(
            said(&run(&t, &["branch", "list"])).contains("heads/x"),
            "{state}: heads/x is not there"
        );
        let _ = std::fs::remove_dir_all(&t);
    }
    // Another branch's stopped adoption: refused, nothing written; its own delivery finishes it; then this one.
    let t = fx.state(Kind::Records, "other12");
    let before = support::store_bytes_but_the_caches(&t);
    let refused = import_without_a_key(&t, "heads/x");
    assert_ne!(code(&refused), 0, "{}", said(&refused));
    assert_eq!(support::store_bytes_but_the_caches(&t), before);
    for branch in ["heads/y", "heads/x"] {
        let output = import_without_a_key(&t, branch);
        assert_eq!(code(&output), 0, "{branch}: {}", said(&output));
    }
    assert_eq!(verify_code(&t), 0);
    let branches = said(&run(&t, &["branch", "list"]));
    assert!(
        branches.contains("heads/x") && branches.contains("heads/y"),
        "{branches}"
    );
    let _ = std::fs::remove_dir_all(&t);
    let _ = std::fs::remove_dir_all(&fx.root);
}

/// `verify` and `doctor` name no command that refuses where they stand: beside a ref publication that stopped, the tail of the log is not sent to `--repair-tails`, and each
/// command either names is run.
#[test]
fn verify_and_doctor_name_no_command_that_refuses_beside_a_stopped_publication() {
    let fx = Fixture::new("part7-names");
    for state in ["own0", "own12", "own60", "ownm1", "other12", "otherm1"] {
        let t = fx.state(Kind::Bundle, state);
        for (what, report) in [
            ("verify", said(&support::verify(&t))),
            ("doctor", said(&run(&t, &["doctor"]))),
        ] {
            assert!(
                !report.contains("--repair-tails"),
                "{state}: {what} names `--repair-tails` beside a stopped ref publication:\n{report}"
            );
            let named = mending_commands(&report);
            assert!(
                !named.is_empty(),
                "{state}: {what} names no way out:\n{report}"
            );
            for command in &named {
                let copy = fx.root.join("copy-of-t");
                copy_of(&t, &copy);
                let output = run(&copy, &words(command));
                assert_eq!(
                    code(&output),
                    0,
                    "{state}: {what} names `{command}`, which refuses: {}",
                    said(&output)
                );
            }
        }
        let _ = std::fs::remove_dir_all(&t);
    }
    // Where no publication stopped, the repair is the way, and it works.
    let t = fx.state(Kind::Bundle, "foreign12");
    let report = said(&support::verify(&t));
    let doctor = said(&run(&t, &["doctor"]));
    assert!(
        report.contains("--repair-tails") || doctor.contains("--repair-tails"),
        "a leftover that no publication follows is not sent to `--repair-tails`:\n{report}\n{doctor}"
    );
    support::ok(
        &run(&t, &["doctor", "--repair-tails"]),
        "doctor --repair-tails",
    );
    assert_eq!(verify_code(&t), 0);
    let _ = std::fs::remove_dir_all(&fx.root);
}

/// **Beside the journal of a stopped archive import, `verify` and `doctor` name what works there: the same import again, or the cancel; not `ref complete`**, which refuses
/// like every writer while the journal is present. Where the journal does not read, only the cancel. The text, `verify --format json` (the issue's message and the way out's)
/// and `doctor` say the same, and the way out's typed repair is `manual`. (The journal is made by hand: `verify` reads only its id; the real stopped imports are walked by
/// `torn_log_archive_adopt` in `real_kill_sweep`.)
#[test]
fn verify_and_doctor_name_the_import_and_not_ref_complete_beside_an_import_journal() {
    let fx = Fixture::new("part7-journal-words");
    for readable in [true, false] {
        let t = fx.state(Kind::Bundle, "own12");
        let mut journal = b"PRIMPJ01".to_vec();
        journal.extend([0_u8, 1]);
        journal.extend(0_u8..32);
        journal.extend([0_u8, 0]);
        let checksum = prikk_hash::sha256(&journal);
        journal.extend_from_slice(&checksum);
        let id = if readable {
            prikk_hash::to_hex(&journal[10..42])[..16].to_string()
        } else {
            journal.pop();
            prikk_hash::to_hex(&prikk_hash::sha256(&journal))[..16].to_string()
        };
        std::fs::create_dir_all(t.join(".prikk/import")).unwrap();
        std::fs::write(t.join(".prikk/import/journal"), &journal).unwrap();
        let cancel = format!("`prikk doctor --cancel-import {id}`");

        let verify = said(&support::verify(&t));
        let doctor = said(&run(&t, &["doctor"]));
        let json_output = support::prikk(&t)
            .args(["verify", "--format", "json"])
            .output()
            .unwrap();
        let json = support::json::parse(&String::from_utf8_lossy(&json_output.stdout));
        let issue_message = json
            .get("ref_publication_issues")
            .as_array()
            .iter()
            .find(|issue| issue.get("code").as_str() == "PRIKK-VERIFY-REF-POINTER-LEADS-LOG")
            .expect("the pointer leads the log")
            .get("message")
            .as_str()
            .to_string();
        let ways = json.get("ways_out").as_array();
        let way = ways
            .iter()
            .find(|way| way.get("kind").as_str() == "ref-publication")
            .expect("a ref-publication way out");
        let way_message = way.get("message").as_str().to_string();
        assert_eq!(way.get("repair").get("action").as_str(), "manual");
        for (what, text) in [
            ("verify", &verify),
            ("doctor", &doctor),
            ("the issue's message in JSON", &issue_message),
            ("the way out's message in JSON", &way_message),
        ] {
            let label = format!("readable {readable}, {what}");
            assert!(
                !text.contains("prikk ref complete"),
                "{label} names `ref complete`:\n{text}"
            );
            assert!(
                text.contains(&cancel),
                "{label} does not name the cancel {cancel}:\n{text}"
            );
            if readable {
                assert!(
                    text.contains("run the same import again (it resumes"),
                    "{label} does not name the import again:\n{text}"
                );
            } else {
                assert!(
                    text.contains("does not read") && !text.contains("(it resumes"),
                    "{label}: a journal that does not read has the cancel only:\n{text}"
                );
            }
        }
        // The one sentence, in the three places that print a way out.
        assert!(
            issue_message.ends_with(&way_message),
            "{issue_message}\n{way_message}"
        );
        let _ = std::fs::remove_dir_all(&t);
    }
    let _ = std::fs::remove_dir_all(&fx.root);
}

/// `archive export` refuses a ref log with damage inside it (no import takes the archive of it), writes nothing, and the way it names works: a bundle of each branch,
/// adopted in a new repository. A torn tail is not damage inside: the export still works.
#[test]
fn archive_export_refuses_a_ref_log_with_damage_inside_and_names_a_way_that_works() {
    let fx = Fixture::new("part7-export");
    let torn = fx.state(Kind::Bundle, "foreign12");
    let archive = fx.root.join("torn.a");
    let output = run(&torn, &["archive", "export", archive.to_str().unwrap()]);
    assert_eq!(
        code(&output),
        0,
        "a torn tail is not damage inside: {}",
        said(&output)
    );
    assert_eq!(
        code(&run(
            &torn,
            &["archive", "verify", archive.to_str().unwrap()]
        )),
        0
    );

    let damaged = fx.state(Kind::Bundle, "foreign12");
    let log = damaged.join(LOG);
    let bytes = std::fs::read(&log).unwrap();
    append(&log, &bytes); // a whole copy of the log behind the torn bytes: damage inside, not a tail
    let target = fx.root.join("damaged.a");
    let refused = run(&damaged, &["archive", "export", target.to_str().unwrap()]);
    let text = said(&refused);
    assert_ne!(
        code(&refused),
        0,
        "the export went on over a damaged ref log: {text}"
    );
    assert!(!target.exists(), "a refused export left a file");
    assert!(
        text.contains("bundle export --ref"),
        "the refusal names no way out: {text}"
    );

    // The way it names: a bundle of the branch over the damaged log, adopted in a new repository.
    let bundle = fx.root.join("main-over-damage.b");
    let made = run(
        &damaged,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            bundle.to_str().unwrap(),
        ],
    );
    assert_eq!(
        code(&made),
        0,
        "the named way does not work: {}",
        said(&made)
    );
    let fresh = fx.root.join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    support::init(&fresh);
    support::trust_maintainer(&fresh);
    let adopted = run(
        &fresh,
        &[
            "bundle",
            "import",
            "--input",
            bundle.to_str().unwrap(),
            "--adopt",
        ],
    );
    assert_eq!(code(&adopted), 0, "{}", said(&adopted));
    assert_eq!(verify_code(&fresh), 0);
    let _ = std::fs::remove_dir_all(&fx.root);
}

/// `bundle export --with-ref-log` of a branch whose own publication stopped refuses naming the command that finishes it, and says the export without the option works.
#[test]
fn a_bundle_with_the_ref_log_of_a_stopped_publication_names_the_way_and_the_export_without_it() {
    let fx = Fixture::new("part7-bundle-export");
    let t = fx.state(Kind::Bundle, "own12");
    let out = fx.root.join("o.b");
    let with = run(
        &t,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/x",
            "--with-ref-log",
            "--output",
            out.to_str().unwrap(),
        ],
    );
    let text = said(&with);
    assert_ne!(code(&with), 0, "{text}");
    assert!(text.contains("prikk ref complete heads/x"), "{text}");
    assert!(text.contains("without `--with-ref-log`"), "{text}");
    let without = run(
        &t,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/x",
            "--output",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code(&without), 0, "{}", said(&without));
    let _ = std::fs::remove_dir_all(&fx.root);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------
// The sweep: a torn tail on every appended file, then every writing command. `verify` that passed must not fail afterwards.
// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------

/// What a row needs from the repository it runs in.
struct World {
    format: u8,
    root: PathBuf,
    /// The repository the rows run in.
    base: PathBuf,
    /// Files the rows import.
    files: PathBuf,
    /// The claim `sync seal` seals (the id of the one accepted claim), if the world has one.
    claim: Option<String>,
}

fn last_patch_id(status_json: &str) -> String {
    let at = status_json.rfind("\"patch_id\"").expect("a queued patch");
    let rest = &status_json[at + "\"patch_id\"".len()..];
    let start = rest.find(|c: char| c.is_ascii_hexdigit()).unwrap();
    rest[start..start + 64].to_string()
}

/// The world of the architect's `sweep.sh`: a destination that holds a received branch, a sealed local commit and a commit taken back.
fn world_of_imports(format: u8) -> World {
    let root = support::unique_repo(&format!("part7-sweep-imports-{format}"));
    let src = root.join("src");
    let files = root.join("files");
    let base = root.join("base");
    for dir in [&src, &files, &base] {
        std::fs::create_dir_all(dir).unwrap();
    }
    support::init(&src);
    if format == 12 {
        support::ok(
            &run(&src, &["format", "upgrade", "--to", "12"]),
            "format upgrade",
        );
    }
    support::generation(&src, "heads/main", "a.txt", b"1\n", "one");
    support::ok(
        &run(
            &src,
            &["archive", "export", files.join("1.a").to_str().unwrap()],
        ),
        "archive export",
    );
    support::ok(
        &run(
            &src,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                files.join("1.b").to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    support::generation(&src, "heads/main", "a.txt", b"1\n2\n", "two");
    support::ok(
        &run(
            &src,
            &["archive", "export", files.join("2.a").to_str().unwrap()],
        ),
        "archive export",
    );
    support::ok(
        &run(
            &src,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                files.join("2.b").to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    support::init(&base);
    if format == 12 {
        support::ok(
            &run(&base, &["format", "upgrade", "--to", "12"]),
            "format upgrade",
        );
    }
    support::trust_maintainer(&base);
    support::ok(
        &run(
            &base,
            &["archive", "import", files.join("1.a").to_str().unwrap()],
        ),
        "archive import",
    );
    support::generation(&base, "heads/main", "l.txt", b"l\n", "l");
    std::fs::write(base.join("q.txt"), "q\n").unwrap();
    support::ok(&support::commit(&base, "heads/main", "q"), "commit q");
    let status = said(&run(&base, &["status", "--format", "json"]));
    support::ok(
        &run(&base, &["uncommit", &last_patch_id(&status)]),
        "uncommit",
    );
    World {
        format,
        root,
        base,
        files,
        claim: None,
    }
}

/// The world of `received adopt` (0.73.0 step 1, part 2): a destination that holds a received branch from a plain import, has the sender's key adopted, and has no local branch of that name.
fn world_of_a_received_branch() -> World {
    let root = support::unique_repo("part7-sweep-received");
    let src = root.join("src");
    let files = root.join("files");
    let base = root.join("base");
    for dir in [&src, &files, &base] {
        std::fs::create_dir_all(dir).unwrap();
    }
    support::init(&src);
    support::generation(&src, "heads/main", "a.txt", b"1\n", "one");
    support::ok(
        &run(
            &src,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                files.join("1.b").to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    support::init(&base);
    support::trust_maintainer(&base);
    support::ok(
        &run(
            &base,
            &[
                "bundle",
                "import",
                "--input",
                files.join("1.b").to_str().unwrap(),
            ],
        ),
        "bundle import",
    );
    World {
        format: 10,
        root,
        base,
        files,
        claim: None,
    }
}

/// A destination whose main is an adopted copy of the source's, with one accepted claim waiting to be sealed, a closed branch and two branches that merge.
fn world_of_branches() -> World {
    let root = support::unique_repo("part7-sweep-branches");
    let src = root.join("src");
    let files = root.join("files");
    let base = root.join("base");
    for dir in [&src, &files, &base] {
        std::fs::create_dir_all(dir).unwrap();
    }
    support::init(&src);
    support::generation(&src, "heads/main", "a.txt", b"1\n", "one");
    support::ok(
        &run(
            &src,
            &["archive", "export", files.join("1.a").to_str().unwrap()],
        ),
        "archive export",
    );
    support::init(&base);
    support::trust_maintainer(&base);
    support::ok(
        &run(
            &base,
            &[
                "archive",
                "import",
                files.join("1.a").to_str().unwrap(),
                "--adopt",
            ],
        ),
        "archive import --adopt",
    );
    support::ok(
        &run(
            &base,
            &[
                "sync",
                "have",
                "heads/main",
                "--output",
                files.join("have.bin").to_str().unwrap(),
            ],
        ),
        "sync have",
    );
    support::generation(&src, "heads/main", "a.txt", b"1\n2\n", "two");
    support::ok(
        &support::tag_create(&src, "tags/v", "heads/main"),
        "tag create",
    );
    support::ok(
        &run(
            &src,
            &[
                "sync",
                "build",
                "heads/main",
                "--have",
                files.join("have.bin").to_str().unwrap(),
                "--output",
                files.join("art.bin").to_str().unwrap(),
            ],
        ),
        "sync build",
    );
    support::generation(&src, "heads/main", "a.txt", b"1\n2\n3\n", "three");
    support::ok(
        &run(
            &src,
            &[
                "sync",
                "build",
                "heads/main",
                "--have",
                files.join("have.bin").to_str().unwrap(),
                "--output",
                files.join("art2.bin").to_str().unwrap(),
            ],
        ),
        "sync build",
    );
    // The claim the row seals: accepted now, sealed by the row.
    let accepted = run(
        &base,
        &[
            "sync",
            "accept",
            files.join("art.bin").to_str().unwrap(),
            "--claims-out",
            files.join("claims").to_str().unwrap(),
        ],
    );
    support::ok(&accepted, "sync accept");
    let claim = std::fs::read_to_string(files.join("claims"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    // A closed branch to reopen, a branch to close, two branches that merge.
    for branch in ["heads/old", "heads/x", "heads/m"] {
        support::ok(
            &support::branch_create(&base, branch, "heads/main"),
            "branch create",
        );
    }
    support::ok(&support::branch_close(&base, "heads/old"), "branch close");
    support::ok(
        &run(&base, &["branch", "switch", "heads/m"]),
        "branch switch",
    );
    support::generation(&base, "heads/m", "m.txt", b"m\n", "m");
    support::ok(
        &run(&base, &["branch", "switch", "heads/main"]),
        "branch switch",
    );
    support::generation(&base, "heads/main", "n.txt", b"n\n", "n");
    World {
        format: 0,
        root,
        base,
        files,
        claim: Some(claim),
    }
}

/// One writing command: the words it starts with (for the check against the command list), and what runs it.
struct Row {
    name: &'static str,
    /// `<command>` or `<command> <subcommand>` as the help lists it.
    covers: &'static [&'static str],
    run: fn(&Path, &World) -> Output,
    /// Which world it needs.
    world: usize,
    /// The repository format the row works in (`0`: any). `trust author retire` is a format-12 command; `format upgrade` is the step from 10.
    format: u8,
}

fn ok_or_not(output: Output) -> Output {
    output
}

fn rows() -> Vec<Row> {
    vec![
        Row {
            name: "commit-seal",
            covers: &["commit", "seal"],
            world: 0,
            format: 0,
            run: |t, _| {
                std::fs::write(t.join("z.txt"), "z\n").unwrap();
                let committed = support::commit(t, "heads/main", "z");
                if code(&committed) != 0 {
                    return committed;
                }
                support::seal(t, "heads/main")
            },
        },
        Row {
            name: "branch create",
            covers: &["branch create"],
            world: 0,
            format: 0,
            run: |t, _| support::branch_create(t, "heads/y2", "heads/main"),
        },
        Row {
            name: "bundle import",
            covers: &["bundle import"],
            world: 0,
            format: 0,
            run: |t, w| {
                run(
                    t,
                    &[
                        "bundle",
                        "import",
                        "--input",
                        w.files.join("2.b").to_str().unwrap(),
                        "--allow-non-fast-forward",
                    ],
                )
            },
        },
        Row {
            name: "archive import",
            covers: &["archive import"],
            world: 0,
            format: 0,
            run: |t, w| {
                run(
                    t,
                    &["archive", "import", w.files.join("2.a").to_str().unwrap()],
                )
            },
        },
        Row {
            name: "archive import --adopt",
            covers: &["archive import"],
            world: 0,
            format: 0,
            run: |t, w| {
                run(
                    t,
                    &[
                        "archive",
                        "import",
                        w.files.join("2.a").to_str().unwrap(),
                        "--adopt",
                    ],
                )
            },
        },
        Row {
            name: "bundle import --adopt",
            covers: &["bundle import"],
            world: 0,
            format: 0,
            run: |t, w| {
                run(
                    t,
                    &[
                        "bundle",
                        "import",
                        "--input",
                        w.files.join("2.b").to_str().unwrap(),
                        "--adopt",
                        "--allow-non-fast-forward",
                    ],
                )
            },
        },
        Row {
            name: "received adopt",
            covers: &["received adopt"],
            world: 2,
            format: 0,
            run: |t, _| run(t, &["received", "adopt", "remotes/heads/main"]),
        },
        Row {
            name: "received remove",
            covers: &["received remove"],
            world: 0,
            format: 0,
            run: |t, _| run(t, &["received", "remove", "remotes/heads/main"]),
        },
        Row {
            name: "compact",
            covers: &["compact"],
            world: 0,
            format: 0,
            run: |t, _| run(t, &["compact", "--received-index"]),
        },
        Row {
            name: "trust maintainer add",
            covers: &["trust maintainer add"],
            world: 0,
            format: 0,
            run: |t, _| {
                run(
                    t,
                    &[
                        "trust",
                        "maintainer",
                        "add",
                        "--key-id",
                        "extra-maintainer",
                        "--public-key",
                        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
                    ],
                )
            },
        },
        Row {
            name: "tag create",
            covers: &["tag create"],
            world: 0,
            format: 0,
            run: |t, _| support::tag_create(t, "tags/v", "heads/main"),
        },
        Row {
            name: "trust author retire",
            covers: &["trust author retire"],
            world: 0,
            format: 12,
            run: |t, _| {
                run(
                    t,
                    &[
                        "trust",
                        "author",
                        "retire",
                        "--key-id",
                        support::AUTHOR_KEY_ID,
                    ],
                )
            },
        },
        Row {
            name: "format upgrade",
            covers: &["format upgrade"],
            world: 0,
            format: 10,
            run: |t, _| run(t, &["format", "upgrade", "--to", "12"]),
        },
        Row {
            name: "uncommit",
            covers: &["uncommit"],
            world: 0,
            format: 0,
            run: |t, _| {
                std::fs::write(t.join("u.txt"), "u\n").unwrap();
                let committed = support::commit(t, "heads/main", "u");
                if code(&committed) != 0 {
                    return committed;
                }
                let status = said(&run(t, &["status", "--format", "json"]));
                run(t, &["uncommit", &last_patch_id(&status)])
            },
        },
        // The branches world.
        Row {
            name: "branch close",
            covers: &["branch close"],
            world: 1,
            format: 0,
            run: |t, _| support::branch_close(t, "heads/x"),
        },
        Row {
            name: "branch reopen",
            covers: &["branch reopen"],
            world: 1,
            format: 0,
            run: |t, _| run(t, &["branch", "reopen", "heads/old"]),
        },
        Row {
            name: "ref complete",
            covers: &["ref complete"],
            world: 1,
            format: 0,
            run: |t, _| run(t, &["ref", "complete", "heads/main"]),
        },
        Row {
            name: "merge",
            covers: &["merge"],
            world: 1,
            format: 0,
            run: |t, _| {
                run(
                    t,
                    &[
                        "merge",
                        "--allow-no-audit",
                        "--into",
                        "heads/main",
                        "--from",
                        "heads/m",
                    ],
                )
            },
        },
        Row {
            name: "sync accept",
            covers: &["sync accept"],
            world: 1,
            format: 0,
            run: |t, w| {
                run(
                    t,
                    &["sync", "accept", w.files.join("art2.bin").to_str().unwrap()],
                )
            },
        },
        Row {
            name: "sync seal",
            covers: &["sync seal"],
            world: 1,
            format: 0,
            run: |t, w| {
                run(
                    t,
                    &[
                        "sync",
                        "seal",
                        "heads/main",
                        "--claim",
                        w.claim.as_ref().unwrap(),
                    ],
                )
            },
        },
        Row {
            name: "sync seal, adopt-tag",
            covers: &["sync seal", "sync adopt-tag"],
            world: 1,
            format: 0,
            run: |t, w| {
                let sealed = ok_or_not(run(
                    t,
                    &[
                        "sync",
                        "seal",
                        "heads/main",
                        "--claim",
                        w.claim.as_ref().unwrap(),
                    ],
                ));
                if code(&sealed) != 0 {
                    return sealed;
                }
                run(t, &["sync", "adopt-tag", "tags/v"])
            },
        },
    ]
}

/// The commands the help lists that write nothing a torn tail on an appended file could matter to, or whose appended file no publication of a ref log goes behind, each with the
/// reason. **A command that is neither here nor in a row fails `every_writing_command_has_a_row_or_a_reason`.**
const NOT_SWEPT: &[(&str, &str)] = &[
    (
        "setup",
        "makes a repository and keys: nothing in an existing store to tear",
    ),
    (
        "init",
        "makes a repository: nothing in an existing store to tear",
    ),
    (
        "key",
        "writes key files, never an appended file of the store",
    ),
    (
        "config",
        "reads and sets settings outside the store's appended files",
    ),
    ("status", "reads"),
    ("worktree-status", "reads"),
    (
        "mv",
        "declares a rename in the work queue, which the commit row's queue tail also stands for; the work queue is not a file a ref log's end sits behind",
    ),
    ("log", "reads"),
    ("show", "reads"),
    ("diff", "reads"),
    ("tree", "reads"),
    ("cat", "reads"),
    ("extract", "reads; writes a new directory outside the store"),
    (
        "checkout",
        "writes the worktree and its marker, not the appended files of the store",
    ),
    ("branch list", "reads"),
    (
        "branch switch",
        "writes the worktree and the current-branch marker",
    ),
    ("tag list", "reads"),
    (
        "bundle export",
        "reads the store; its refusals are tested above",
    ),
    (
        "bundle preview",
        "reads; shares the importer's decision, tested above",
    ),
    ("bundle verify", "reads"),
    (
        "archive export",
        "reads the store; its refusals are tested above",
    ),
    ("archive verify", "reads"),
    ("sync summary", "reads"),
    ("sync compare", "reads"),
    ("sync have", "reads; writes a file outside the store"),
    ("sync build", "reads; writes a file outside the store"),
    ("sync pending", "reads"),
    (
        "sync unaccept",
        "writes the log of work taken back, a file no ref publication goes behind (0.72.0's own rows)",
    ),
    ("sync tags", "reads"),
    (
        "trust maintainer remove",
        "appends to the trust record; the trust record's own rows (`trust maintainer add`) stand for the appender",
    ),
    (
        "trust maintainer retire",
        "appends to the trust record, as above",
    ),
    (
        "trust maintainer rotate",
        "appends to the trust record, as above",
    ),
    ("trust maintainer list", "reads"),
    ("trust maintainer check", "reads"),
    ("trust author list", "reads"),
    ("trust statement", "appends to the trust record, as above"),
    ("trust export", "reads; writes a file outside the store"),
    (
        "trust import",
        "writes the trust record of a fresh repository only",
    ),
    ("trust apply", "appends to the trust record, as above"),
    ("merge-plan", "reads"),
    ("merge-evidence", "reads"),
    ("inverse-plan", "reads"),
    ("rollback-preview", "reads"),
    (
        "rollback-draft",
        "queues a patch in the work queue, as `commit` does",
    ),
    ("rollback-draft-verify", "reads"),
    ("verify", "reads"),
    (
        "doctor",
        "the repairs are the way out the sweep follows; each has its own real-kill row",
    ),
    ("unlock", "removes lock files"),
    ("format show", "reads"),
];

fn help_lines(args: &[&str]) -> String {
    let output = support::prikk(Path::new(".")).args(args).output().unwrap();
    said(&output)
}

/// Every command and subcommand the help lists, as `<command>` or `<command> <subcommand>` (a group's own lines are read from the group's help).
fn listed_commands() -> Vec<String> {
    let mut found = Vec::new();
    let top = help_lines(&["--help"]);
    let groups = [
        "branch", "tag", "ref", "bundle", "archive", "sync", "received", "trust", "compact",
        "format", "merge",
    ];
    for line in top.lines() {
        let trimmed = line.trim_start();
        if line.starts_with("  ") && !line.starts_with("   ") {
            if let Some(name) = trimmed.split_whitespace().next() {
                if !groups.contains(&name) && name != "prikk" {
                    found.push(name.to_string());
                }
            }
        }
    }
    for group in groups {
        let help = help_lines(&[group, "--help"]);
        let mut subs = std::collections::BTreeSet::new();
        for line in help.lines() {
            let mut parts = line.split_whitespace();
            if parts.next() == Some("prikk") && parts.next() == Some(group) {
                let sub = parts.next().unwrap_or("");
                // `prikk branch [list]`, `prikk compact --all`, `prikk merge --allow-no-audit ...`: the group is the command.
                if sub.starts_with('[') {
                    subs.insert(format!("{group} list"));
                } else if sub.is_empty() || sub.starts_with("--") {
                    subs.insert(group.to_string());
                } else if group == "trust" && matches!(sub, "maintainer" | "author") {
                    let third = parts.next().unwrap_or("");
                    subs.insert(format!("{group} {sub} {third}"));
                } else {
                    subs.insert(format!("{group} {sub}"));
                }
            }
        }
        found.extend(subs);
    }
    found
}

/// **A new writer without a row fails this test.** Every command the help lists is covered by a row of the sweep or named in `NOT_SWEPT` with its reason.
#[test]
fn every_writing_command_has_a_row_or_a_reason() {
    let covered: std::collections::BTreeSet<&str> = rows()
        .iter()
        .flat_map(|row| row.covers.iter().copied())
        .collect();
    let exempt: std::collections::BTreeSet<&str> =
        NOT_SWEPT.iter().map(|(name, _)| *name).collect();
    let listed = listed_commands();
    assert!(listed.len() > 40, "the help was not read: {listed:?}");
    let mut missing = Vec::new();
    for command in &listed {
        let by_prefix = |set: &std::collections::BTreeSet<&str>| {
            set.iter()
                .any(|name| command == name || command.starts_with(&format!("{name} ")))
        };
        // A row for `trust maintainer add` covers that command only; the `trust statement ...` lines are one command in the exemptions.
        if !by_prefix(&covered) && !by_prefix(&exempt) {
            missing.push(command.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "commands with neither a row of the sweep nor a reason in NOT_SWEPT: {missing:?}"
    );
    // The lists are not stale: every name in either list is a command the help lists.
    for name in covered.iter().chain(exempt.iter()) {
        assert!(
            listed
                .iter()
                .any(|command| command == name || command.starts_with(&format!("{name} "))),
            "`{name}` is in the sweep's lists and the help does not list it"
        );
    }
}

/// The appended files of the repository the rows run in (their path under the repository).
fn appended_files(base: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![base.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let relative = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if relative.contains("/cache/") || len(&path) == 0 {
                continue;
            }
            let appended = name.ends_with(".container")
                || name.ends_with(".log")
                || name.ends_with(".wal")
                || name.contains("chain")
                || name.contains("witness")
                || name.contains("anchor");
            if appended {
                found.push(relative);
            }
        }
    }
    found.sort();
    found
}

/// The rows that publish a ref and are refused over a leftover at the end of the ref log that no lead of theirs explains.
const PUBLISHERS: &[&str] = &[
    "branch create",
    "tag create",
    "branch close",
    "branch reopen",
    "merge",
    "sync seal",
    "sync seal, adopt-tag",
    "received adopt",
];

fn sweep(world: &World, world_number: usize) -> (usize, Vec<String>) {
    let mut cases = 0;
    let mut bad = Vec::new();
    for file in appended_files(&world.base) {
        for row in rows().into_iter().filter(|row| {
            row.world == world_number && (row.format == 0 || row.format == world.format)
        }) {
            let t = world.root.join("t");
            copy_of(&world.base, &t);
            let bytes = std::fs::read(t.join(&file)).unwrap();
            append(&t.join(&file), &bytes[..12.min(bytes.len())]);
            let before = verify_code(&t);
            let store_before = support::store_bytes_but_the_caches(&t);
            let output = (row.run)(&t, world);
            let after = verify_code(&t);
            cases += 1;
            // A refusal over a leftover at the end of the ref log or of the received index writes nothing (Rule D: before the first write), and a publishing command
            // names the repair. The two rows that do work before the part that refuses (a commit, then a seal) are the rows of the work queue, not of this rule.
            // A command that publishes a ref over a leftover that is nobody's publication refuses (it does not cut what is not its own).
            if before == 0 && file == LOG && PUBLISHERS.contains(&row.name) && code(&output) == 0 {
                bad.push(format!("{file} | {} went on over a leftover at the end of the ref log that no pointer of its own leads", row.name));
            }
            let ends = file == LOG || file.ends_with("received-index-a.container");
            if before == 0
                && ends
                && code(&output) != 0
                && !matches!(row.name, "commit-seal" | "uncommit")
            {
                if support::store_bytes_but_the_caches(&t) != store_before {
                    bad.push(format!(
                        "{file} | {} refused (exit {}) and wrote: {}",
                        row.name,
                        code(&output),
                        said(&output).lines().next().unwrap_or("")
                    ));
                }
                if file == LOG
                    && PUBLISHERS.contains(&row.name)
                    && !said(&output).contains("prikk doctor --repair-tails")
                {
                    bad.push(format!(
                        "{file} | {} refused and did not name `prikk doctor --repair-tails`: {}",
                        row.name,
                        said(&output).lines().next().unwrap_or("")
                    ));
                }
            }
            if before == 0 && after != 0 {
                bad.push(format!(
                    "{file} | {} (exit {}): verify 0 before, {after} after: {}",
                    row.name,
                    code(&output),
                    said(&support::verify(&t))
                        .lines()
                        .find(|line| line.contains("rror") || line.contains("ail"))
                        .unwrap_or("")
                ));
            }
            let _ = std::fs::remove_dir_all(&t);
        }
    }
    (cases, bad)
}

/// A torn tail (the first twelve bytes of the file's own first record) on each appended file of the repository, then each writing command: where `verify` passed before, it
/// passes after. **The sweep can fail**: before this round it found two rows over the ref log and the received index in each of formats 10 and 12 (the architect's
/// `sweep.sh` on 0.72.0).
#[test]
fn no_writing_command_turns_a_torn_tail_into_damage_in_the_imports_world_of_format_10() {
    let world = world_of_imports(10);
    let (cases, bad) = sweep(&world, 0);
    assert!(cases >= 100, "the sweep ran {cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases}:\n{}",
        bad.len(),
        bad.join("\n")
    );
    let _ = std::fs::remove_dir_all(&world.root);
}

#[test]
fn no_writing_command_turns_a_torn_tail_into_damage_in_the_imports_world_of_format_12() {
    let world = world_of_imports(12);
    let (cases, bad) = sweep(&world, 0);
    assert!(cases >= 100, "the sweep ran {cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases}:\n{}",
        bad.len(),
        bad.join("\n")
    );
    let _ = std::fs::remove_dir_all(&world.root);
}

#[test]
fn no_writing_command_turns_a_torn_tail_into_damage_in_the_received_branch_world() {
    let world = world_of_a_received_branch();
    let (cases, bad) = sweep(&world, 2);
    assert!(cases >= 5, "the sweep ran {cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases}:\n{}",
        bad.len(),
        bad.join("\n")
    );
    let _ = std::fs::remove_dir_all(&world.root);
}

#[test]
fn no_writing_command_turns_a_torn_tail_into_damage_in_the_branches_world() {
    let world = world_of_branches();
    let (cases, bad) = sweep(&world, 1);
    assert!(cases >= 50, "the sweep ran {cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases}:\n{}",
        bad.len(),
        bad.join("\n")
    );
    let _ = std::fs::remove_dir_all(&world.root);
}

/// The rows themselves do their work where nothing is torn: each row either goes through or refuses for a reason the row's world explains; a row that never does anything would
/// leave the sweep unable to fail.
#[test]
fn every_row_of_the_sweep_does_something_in_a_sound_repository() {
    let mut did = Vec::new();
    for (number, make) in [
        (0_usize, (|| world_of_imports(10)) as fn() -> World),
        (0, || world_of_imports(12)),
        (1, world_of_branches),
        (2, world_of_a_received_branch),
    ] {
        let world = make();
        for row in rows()
            .into_iter()
            .filter(|row| row.world == number && (row.format == 0 || row.format == world.format))
        {
            let t = world.root.join("sound");
            copy_of(&world.base, &t);
            let before = support::store_bytes_but_the_caches(&t);
            let output = (row.run)(&t, &world);
            let changed = support::store_bytes_but_the_caches(&t) != before;
            if !changed {
                did.push(format!(
                    "{}: exit {}, changed nothing: {}",
                    row.name,
                    code(&output),
                    said(&output).lines().next().unwrap_or("")
                ));
            }
            let _ = std::fs::remove_dir_all(&t);
        }
        let _ = std::fs::remove_dir_all(&world.root);
    }
    // `ref complete` of a branch with nothing to complete changes nothing, and says so; `format upgrade --to 12` of a repository already at 12 is the same.
    let allowed = ["ref complete"];
    let idle: Vec<&String> = did
        .iter()
        .filter(|line| !allowed.iter().any(|name| line.starts_with(name)))
        .collect();
    assert!(
        idle.is_empty(),
        "rows that do nothing in a sound repository: {idle:?}"
    );
}

/// The append to the received index makes the tail check itself, so that no writer can forget it: over a tail it refuses and writes nothing, over a whole file it appends.
/// (The importers check before their first write; this is the last resort behind them, and the only place a new writer of the index cannot skip.)
#[test]
fn the_append_to_the_received_index_makes_the_tail_check_itself() {
    let repo = support::unique_repo("part7-received-append");
    support::init(&repo);
    let layout = prikk_store::RepositoryLayout::open(repo.clone()).expect("open the layout");
    let id = |n: u8| prikk_object::ObjectId::from_bytes([n; 32]);
    prikk_store::write_received_pointer_for_test(&layout, "remotes/heads/one", id(1))
        .expect("the first append");
    let file = repo.join(".prikk/refs/containers/received-index-a.container");
    let whole = std::fs::read(&file).unwrap();
    assert!(!whole.is_empty());
    append(&file, &whole[..12]);
    let before = std::fs::read(&file).unwrap();
    let refused = prikk_store::write_received_pointer_for_test(&layout, "remotes/heads/two", id(2));
    let error = refused
        .expect_err("an append behind a tail must refuse")
        .to_string();
    assert!(error.contains("--repair-tails"), "{error}");
    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "a refused append wrote"
    );
    truncate(&file, len(&file) - 12);
    prikk_store::write_received_pointer_for_test(&layout, "remotes/heads/two", id(2))
        .expect("an append behind a whole file");
    assert!(
        len(&file) > whole.len() as u64,
        "the append behind a whole file did not append"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

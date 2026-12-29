//! 0.60.0 J-1b (RFC 174 §3.3, §3.4, Amendment 2 §2 and §4): **`details`**, **"the store did not change", per id and only for an id with a test**, and
//! **where `refused` can appear**, generated from the conformance cases.
//!
//! * `details` is the last field of every `refusal-v1`: always written, `null` unless the id defines an object, and built from values the raise site
//!   carries typed, never from the message. Here: `lock-conflict` (`{}` or `{"holder_pid"}`), `interrupted-publication` (`{"ref_name"}`),
//!   `over-max-bytes` (`cat`: `{"size", "max_bytes"}`). The claim ids' objects are tested beside their fixtures
//!   (`extract_and_read/step3f_claim_chain_report.rs`).
//! * **The store-unchanged rows.** For each id in [`STORE_UNCHANGED_ROWS`] a refusal means no byte of the repository directory changed: no ref moved, no
//!   block was sealed, no object became reachable. The rows are read from the same case table the one-document test reads, so a case added there for
//!   a row's id is held by the row. `refused`, `io-failure` and `damaged-repository` have no row.
//!   **Red controls:** (1) [`the_snapshot_sees_a_write`] runs a command that writes and requires the snapshots to differ; (2) the architect's own
//!   perturbation of `refusal::classify` (`PrikkError::LockConflict { .. } => None`) turns the ordinary lock case red; (3) the dev team's perturbation: a
//!   stray write at the start of `main` (not committed; `.git-exclude/logs/0.60.0-J-1b/red-control-*.txt`) turns every row red.
//! * **`refused`'s list** is the cases whose id is `refused`; `PRIKK_J1B_LOG_DIR` makes the test write it to `refused-list.txt`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::process::Output;
#[cfg(unix)]
use std::process::{Child, Command};

use crate::j1a_one_json_document::{
    documents, fixture, nothing_installed, refusal_cases, run, string_field, text,
};
use crate::support;

/// The ids whose row says: *a `refusal-v1` with this id means the store did not change*. Each has a case in the table (asserted) and its test below.
/// `lock-conflict` and `interrupted-publication` are held by their own tests (a live holder, a killed publisher).
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) const STORE_UNCHANGED_ROWS: &[&str] = &[
    "not-a-repository",
    "point-not-found",
    "object-not-found",
    "path-not-found",
    "input-not-found",
    "input-undecodable",
    "destination-exists",
];

/// Every file under `dir`, relative path to bytes. A directory's own existence is part of the picture (an empty directory is listed as `path/`).
pub(crate) fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, at: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = std::fs::read_dir(at)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().display().to_string();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                into.insert(format!("{relative}/"), Vec::new());
                walk(root, &path, into);
            } else if kind.is_file() {
                into.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut into = BTreeMap::new();
    walk(dir, dir, &mut into);
    into
}

/// What differs between two snapshots, for a failure message.
pub(crate) fn difference(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> String {
    let mut lines = Vec::new();
    for (path, bytes) in before {
        match after.get(path) {
            None => lines.push(format!("removed {path}")),
            Some(now) if now != bytes => lines.push(format!("changed {path}")),
            Some(_) => {}
        }
    }
    for path in after.keys() {
        if !before.contains_key(path) {
            lines.push(format!("added {path}"));
        }
    }
    lines.join("; ")
}

/// The text after `"details": ` in a document, without the document's closing brace.
fn details(document: &str) -> &str {
    let (_, after) = document
        .split_once("\"details\": ")
        .unwrap_or_else(|| panic!("no details field: {document}"));
    after
        .strip_suffix('}')
        .unwrap_or_else(|| panic!("details is not the last field: {document}"))
}

/// The one refusal document on stdout, and the exit code and stderr beside it.
fn one_refusal(output: &Output) -> (String, String, i32) {
    let (stdout, stderr, code) = text(output);
    let docs = documents(&stdout).unwrap_or_else(|| panic!("stdout is not documents: {stdout:?}"));
    assert_eq!(docs.len(), 1, "{stdout}\n{stderr}");
    (docs[0].to_string(), stderr, code)
}

/// **Every row's id is in the table, and every case of a row's id leaves the repository byte for byte as it was.** The cases are the one-document
/// test's (`refusal_cases`), so a case added for a row's id is held by the row. **Perturb:** a write at the start of `main` (see the module
/// documentation): every case of every row fails here with the path it wrote.
#[test]
fn a_refusal_of_a_row_id_leaves_the_store_as_it_was() {
    let f = fixture();
    nothing_installed(&f.not_a_repo);
    let cases = refusal_cases(&f);
    for row in STORE_UNCHANGED_ROWS {
        assert!(
            cases.iter().any(|case| case.4 == *row),
            "{row} has a row and no case in the table"
        );
    }
    let mut checked = 0;
    for (name, dir, args, _command, id) in &cases {
        if !STORE_UNCHANGED_ROWS.contains(id) {
            continue;
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let before = snapshot(dir);
        let (stdout, stderr, code) = text(&run(dir, &refs));
        assert_eq!(code, 1, "{name}: {stdout}\n{stderr}");
        let after = snapshot(dir);
        assert_eq!(
            before,
            after,
            "{name} ({id}): the store changed: {}",
            difference(&before, &after)
        );
        checked += 1;
    }
    assert!(checked >= 20, "only {checked} cases were held by a row");
}

/// **Red control for the snapshot itself:** a command that writes (`archive export` to a new file inside the repository; `commit`'s own path is the same
/// to the snapshot) makes the snapshots differ and `difference` names the path. If the snapshot could not see a write, every row above would pass
/// whatever the command did.
#[test]
fn the_snapshot_sees_a_write() {
    let f = fixture();
    let before = snapshot(&f.repo);
    let out = f.repo.join("a-new-file.archive");
    support::ok(
        &run(
            &f.repo,
            &[
                "archive",
                "export",
                out.to_str().unwrap(),
                "--format",
                "json",
            ],
        ),
        "archive export",
    );
    let after = snapshot(&f.repo);
    assert_ne!(before, after);
    assert!(
        difference(&before, &after).contains("a-new-file.archive"),
        "{}",
        difference(&before, &after)
    );
    // And a command that only reads leaves it as it was.
    let again = snapshot(&f.repo);
    support::ok(&run(&f.repo, &["log", "--format", "json"]), "log");
    assert_eq!(again, snapshot(&f.repo));
}

/// **The page's list of where `refused` can appear is the cases whose id is `refused`** (RFC 174 §3.2): generated from the table, never typed.
/// `PRIKK_J1B_LOG_DIR` writes it to `refused-list.txt`: one line per case, `command: case`. A refusal printing `refused` is a case that prints it
/// here; **what no case reaches is not on the list**, and the report says which known paths those are.
#[test]
fn the_refused_list_is_the_cases_that_print_refused() {
    let f = fixture();
    let mut lines: Vec<String> = refusal_cases(&f)
        .iter()
        .filter(|case| case.4 == "refused")
        .map(|case| format!("{}: {}", case.3, case.0))
        .collect();
    lines.sort();
    assert!(!lines.is_empty());
    if let Ok(dir) = std::env::var("PRIKK_J1B_LOG_DIR") {
        std::fs::write(
            Path::new(&dir).join("refused-list.txt"),
            lines.join("\n") + "\n",
        )
        .unwrap();
    }
}

/// A live process that is not this one, and the lock body a running command writes, naming it.
#[cfg(unix)]
fn live_holder(kind: &str) -> (Child, String) {
    let child = Command::new("sleep").arg("60").spawn().unwrap();
    let body = prikk_store::lock_body_naming_running_process_for_test(kind, child.id());
    (child, body)
}

#[cfg(unix)]
fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
fn container_lock(repo: &Path, container: prikk_store::LockableContainer) -> PathBuf {
    prikk_store::RepositoryLayout::open(repo)
        .unwrap()
        .lockable_container_lock_path(container)
}

/// **The ordinary `lock-conflict`** (the J-1a review's required test): a lock file held by a live process, with the wait off, is `lock-conflict`, the
/// prose is on stderr beside it, `details` is `{}` (the judge read no pid, so there is no `holder_pid`), and **no byte of the repository changed**.
/// With a wait of one second the judge reads the holder's pid and `details` is `{"holder_pid": <it>}`.
///
/// **One variant, one shape** (J-1b2 ruling 3): `PrikkError::LockConflict { message, holder_pid }` is every held lock file, whether or not a pid was read.
/// **Red controls:** `PrikkError::LockConflict { .. } => None` in `refusal::classify` makes both halves `refused` (the architect's); `holder_pid` ignored
/// there makes the second half `{}`.
#[cfg(unix)]
#[test]
fn an_ordinary_held_lock_is_lock_conflict_with_the_holders_pid_when_one_was_read() {
    let f = fixture();
    support::trust_maintainer(&f.repo);
    let lock = container_lock(&f.repo, prikk_store::LockableContainer::TrustPolicy);
    let (holder, body) = live_holder("container:trust-policy");
    std::fs::write(&lock, body).unwrap();
    let args = [
        "trust",
        "maintainer",
        "add",
        "--key-id",
        "ed25519-extra",
        "--public-key",
        "0000000000000000000000000000000000000000000000000000000000000002",
        "--format",
        "json",
    ];
    let before = snapshot(&f.repo);

    // The wait is off (the harness sets `PRIKK_LOCK_WAIT_SECONDS=0`): refused at once, no pid read.
    let (doc, stderr, code) = one_refusal(&run(&f.repo, &args));
    assert_eq!(code, 1, "{doc}\n{stderr}");
    assert_eq!(
        string_field(&doc, "refusal").as_deref(),
        Some("lock-conflict"),
        "{doc}"
    );
    assert_eq!(details(&doc), "{}", "{doc}");
    assert!(stderr.contains("lock conflict:"), "{stderr}");
    assert!(stderr.contains("prikk unlock"), "{stderr}");
    assert_eq!(
        before,
        snapshot(&f.repo),
        "{}",
        difference(&before, &snapshot(&f.repo))
    );

    // A wait of one second: the judge reads the pid of the live holder, and the refusal carries it, typed.
    let mut waiting = support::prikk(&f.repo);
    waiting.env("PRIKK_LOCK_WAIT_SECONDS", "1").args(args);
    let (doc, stderr, code) = one_refusal(&waiting.output().unwrap());
    assert_eq!(code, 1, "{doc}\n{stderr}");
    assert_eq!(
        string_field(&doc, "refusal").as_deref(),
        Some("lock-conflict"),
        "{doc}"
    );
    assert_eq!(
        details(&doc),
        format!("{{\"holder_pid\": {}}}", holder.id()),
        "{doc}"
    );
    assert!(stderr.contains("lock conflict:"), "{stderr}");
    assert_eq!(
        before,
        snapshot(&f.repo),
        "{}",
        difference(&before, &snapshot(&f.repo))
    );
    stop(holder);
}

/// **`lock-conflict` for `sync accept`** (RFC 174 Amendment 2 §2; planeter reads the store after it): the object-store lock held by a live process refuses the
/// accept, on stderr with `lock conflict:`, exit 1, and **no byte of the receiving repository changed**; and the same accept, once the lock is gone, writes (so the
/// snapshot can see this repository change). **0.60.0 J-3a: the same refusal under `--format json` is one `refusal-v1` document, `command` `sync-accept`, id
/// `lock-conflict`, with no count and no `sync-accept-v1` field, and the store is as unchanged.**
#[cfg(unix)]
#[test]
fn sync_accept_meeting_a_held_lock_changes_nothing() {
    let sender = support::unique_repo("j1b-sync-sender");
    let receiver = support::unique_repo("j1b-sync-receiver");
    support::init(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"one\n", "gen1");
    support::init(&receiver);
    let scratch = support::unique_repo("j1b-sync-files");
    let have = scratch.join("have.bin");
    support::ok(
        &run(
            &receiver,
            &[
                "sync",
                "have",
                "heads/main",
                "--output",
                have.to_str().unwrap(),
            ],
        ),
        "sync have",
    );
    let artifact = scratch.join("artifact.bin");
    let build = support::prikk(&sender)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args([
            "sync",
            "build",
            "heads/main",
            "--have",
            have.to_str().unwrap(),
            "--output",
            artifact.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    support::ok(&build, "sync build");

    let lock = container_lock(&receiver, prikk_store::LockableContainer::ObjectStore);
    let (holder, body) = live_holder("container:object-store");
    std::fs::write(&lock, body).unwrap();
    let before = snapshot(&receiver);
    let refused = run(&receiver, &["sync", "accept", artifact.to_str().unwrap()]);
    let (stdout, stderr, code) = text(&refused);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(stderr.contains("lock conflict:"), "{stderr}");
    assert_eq!(
        before,
        snapshot(&receiver),
        "{}",
        difference(&before, &snapshot(&receiver))
    );
    let json_refused = run(
        &receiver,
        &[
            "sync",
            "accept",
            artifact.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let (json_stdout, _, json_code) = text(&json_refused);
    assert_eq!(json_code, 1, "{json_stdout}");
    let document = support::json::parse(&json_stdout);
    assert_eq!(document.get("schema_version").as_str(), "refusal-v1");
    assert_eq!(document.get("refusal").as_str(), "lock-conflict");
    assert_eq!(document.get("command").as_str(), "sync-accept");
    assert!(
        !json_stdout.contains("written_object_count"),
        "a refusal carries no count: {json_stdout}"
    );
    assert_eq!(
        before,
        snapshot(&receiver),
        "{}",
        difference(&before, &snapshot(&receiver))
    );

    // The control: the lock gone, the same accept writes.
    stop(holder);
    std::fs::remove_file(&lock).unwrap();
    support::ok(
        &run(&receiver, &["sync", "accept", artifact.to_str().unwrap()]),
        "sync accept, the lock gone",
    );
    assert_ne!(before, snapshot(&receiver), "the accept writes objects");
}

/// **`over-max-bytes`: `cat`'s `{"size", "max_bytes"}`, `extract`'s `{"total_bytes", "max_bytes"}`.** `size` is a file's byte count (`tree`'s and `show`'s);
/// `extract` refuses on the whole point's content, which `extract-report-v1` calls `total_bytes`. **Perturb:** `err.size` set to `None` (`cat`'s `details`
/// `null`), or `extract`'s object back to `null`.
#[test]
fn over_max_bytes_names_the_size_and_the_bound_for_cat_and_nothing_for_extract() {
    let f = fixture();
    let (doc, stderr, code) = one_refusal(&run(
        &f.repo,
        &[
            "cat",
            "--path",
            "a.txt",
            "--max-bytes",
            "3",
            "--format",
            "json",
        ],
    ));
    assert_eq!(code, 1, "{doc}\n{stderr}");
    assert_eq!(
        string_field(&doc, "refusal").as_deref(),
        Some("over-max-bytes"),
        "{doc}"
    );
    // `a.txt` is "one\ntwo\n" at the tip.
    assert_eq!(details(&doc), "{\"size\": 8, \"max_bytes\": 3}", "{doc}");
    assert!(stderr.contains("is 8 bytes"), "{stderr}");

    let out = f.archive.with_file_name("j1b-extract-out");
    let (doc, stderr, code) = one_refusal(&run(
        &f.repo,
        &[
            "extract",
            "--ref",
            "heads/main",
            out.to_str().unwrap(),
            "--max-bytes",
            "3",
            "--format",
            "json",
        ],
    ));
    assert_eq!(code, 1, "{doc}\n{stderr}");
    assert_eq!(
        string_field(&doc, "refusal").as_deref(),
        Some("over-max-bytes"),
        "{doc}"
    );
    // J-1b2 ruling 1: `total_bytes`, the name `extract-report-v1` gives the point's content bytes (not `size`, a file's); `a.txt` is the point's only file.
    assert_eq!(
        details(&doc),
        "{\"total_bytes\": 8, \"max_bytes\": 3}",
        "{doc}"
    );
    assert!(!out.exists(), "nothing was written");
}

/// **`lock-conflict` for the two archive writers** (0.64.0 Series 2f J1; planeter reads the store again after it). Both were `refused`, the fallback, through
/// 0.63.0: each printed the error's text and classified the text's carrier, not the error. A held container lock refuses `archive export` and `archive import`,
/// and the active lock refuses `archive import`, each as one `refusal-v1` document with `details`. **Red control:** `CliError::Failure(err.to_string())` for
/// every error in `keeping_a_lock_conflicts_id`: `refused`, red.
#[cfg(unix)]
#[test]
fn the_archive_writers_meeting_a_held_lock_are_lock_conflict() {
    let f = fixture();
    let archive = f.repo.join("source.prepo");
    support::ok(
        &run(&f.repo, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    let target = support::unique_repo("j1-archive-target");
    support::init(&target);
    let object_lock =
        |repo: &Path| container_lock(repo, prikk_store::LockableContainer::ObjectStore);
    let out = f.repo.join("second.prepo");
    let cases: [(&Path, PathBuf, &str, Vec<&str>, &str); 3] = [
        (
            &f.repo,
            object_lock(&f.repo),
            "container:object-store",
            vec![
                "archive",
                "export",
                out.to_str().unwrap(),
                "--format",
                "json",
            ],
            "archive-export",
        ),
        (
            &target,
            object_lock(&target),
            "container:object-store",
            vec![
                "archive",
                "import",
                archive.to_str().unwrap(),
                "--format",
                "json",
            ],
            "archive-import",
        ),
        (
            &target,
            target.join(".prikk/active/default/active.lock"),
            "active",
            vec![
                "archive",
                "import",
                archive.to_str().unwrap(),
                "--format",
                "json",
            ],
            "archive-import",
        ),
    ];
    for (repo, lock, kind, args, command) in cases {
        let (holder, body) = live_holder(kind);
        std::fs::write(&lock, body).unwrap();
        let before = snapshot(repo);
        let (doc, stderr, code) = one_refusal(&run(repo, &args));
        assert_eq!(code, 1, "{doc}\n{stderr}");
        assert_eq!(
            string_field(&doc, "refusal").as_deref(),
            Some("lock-conflict"),
            "{command} over {kind}: {doc}"
        );
        assert_eq!(
            string_field(&doc, "command").as_deref(),
            Some(command),
            "{doc}"
        );
        assert_eq!(details(&doc), "{}", "{doc}");
        assert!(stderr.contains("lock conflict:"), "{stderr}");
        assert_eq!(before, snapshot(repo), "{command} over {kind}");
        assert!(!out.exists(), "{command}: nothing written");
        std::fs::remove_file(&lock).unwrap();
        stop(holder);
    }
    let _ = std::fs::remove_dir_all(target);
}

/// The ids of the table `### `details`, per id` of `docs/src/reference/json.md`: the first cell of each row, every code span of it, except the
/// closing row `every other id`. **The one home of the list of refusal ids that carry `details`.**
fn ids_with_details_in_json_md() -> std::collections::BTreeSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repository root")
        .join("docs/src/reference/json.md");
    let page = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let mut ids = std::collections::BTreeSet::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with("### ") {
            inside = line.contains("per id");
            continue;
        }
        if !inside
            || !line.starts_with("| ")
            || line.starts_with("| id ")
            || line.starts_with("|---")
        {
            continue;
        }
        let Some(first) = line.split('|').nth(1) else {
            continue;
        };
        if first.contains("every other id") {
            continue;
        }
        for (index, piece) in first.split('`').enumerate() {
            if index % 2 == 1 {
                ids.insert(piece.to_owned());
            }
        }
    }
    ids
}

/// **The page's list of ids with `details` and the program agree on every refusal the conformance cases reach.** An id in the page's table
/// prints an object in `details`; an id that is not in it prints `null`; and every id of the table is a string the program has. Ids with no case
/// in the table (the claim ids, which need a claim chain) are held by their own tests beside their fixtures; the last assertion names how many
/// the cases reached, so a table that stopped being read cannot pass.
/// **Perturb:** remove `over-max-bytes` from the page's table, or add `not-a-repository` to it: this names the id.
#[test]
fn the_details_table_of_json_md_and_the_program_agree_on_every_refusal_the_cases_reach() {
    let documented = ids_with_details_in_json_md();
    assert!(
        documented.len() >= 10,
        "parsed only {documented:?} from the table of json.md"
    );
    let f = fixture();
    let mut reached_with = std::collections::BTreeSet::new();
    for (name, dir, args, _command, id) in &refusal_cases(&f) {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (stdout, stderr, _code) = text(&run(dir, &refs));
        let docs = documents(&stdout)
            .unwrap_or_else(|| panic!("{name}: not documents: {stdout:?}\n{stderr}"));
        let Some(document) = docs.first() else {
            continue;
        };
        let carries = details(document) != "null";
        assert_eq!(
            carries,
            documented.contains(*id),
            "{name} ({id}): the program prints {} in `details`, and the table of json.md {} the id",
            if carries { "an object" } else { "null" },
            if documented.contains(*id) {
                "lists"
            } else {
                "does not list"
            }
        );
        if carries {
            reached_with.insert((*id).to_owned());
        }
    }
    assert!(
        !reached_with.is_empty(),
        "no case reached an id with details"
    );
    // Every documented id is a string the program has (a renamed id cannot stay in the table).
    let mut sources = String::new();
    for directory in [
        "crates/prikk-cli/src",
        "crates/prikk-store/src",
        "crates/prikk-error/src",
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("repository root")
            .join(directory);
        let mut stack = vec![root];
        while let Some(next) = stack.pop() {
            for entry in std::fs::read_dir(&next)
                .expect("read a source directory")
                .flatten()
            {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                    sources.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
                }
            }
        }
    }
    for id in &documented {
        assert!(
            sources.contains(&format!("\"{id}\"")),
            "{id} is in the table of json.md and is not a string of the program"
        );
    }
}

//! 0.70.0 Series 1a (K1): **see who wrote it.** The author key a patch names is shown with its public key, and `prikk trust author list` lists every key this repository has
//! recorded, so that a first sighting can be compared out of band with `prikk key public --role author` on the author's machine.
//!
//! * **The out-of-band check, walked to its end:** an author makes a patch on its machine (B), a receiver (A) accepts it, and the key B prints equals the one A prints in
//!   `trust author list` (text and JSON), `show` (text and JSON), `sync pending` and `sync accept`: with an id chosen by hand (`PRIKK_AUTHOR_KEY_ID`, not a prefix of the key)
//!   and with the id `key generate` derives. **Red control** (`.git-exclude/logs/0.70.0-series-1a/red-controls-k1.txt`, P1): a
//!   wrong key printed in each field fails this test.
//! * **`null`, `unreadable`, and the table of `json.md`, a row each:** nothing recorded; two keys for one id; one key and a signature that does not verify; a damaged store.
//! * **The listing:** its order is the key id's and is stable; it holds an id recorded through a local commit, `sync accept`, `bundle import` and `archive import`; it writes
//!   nothing; an empty store, in any format, exits 0; a damaged entry refuses it, with the same store a patch's `unreadable` names; a torn tail does not.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::j3a_sync_accept_json::{build, out, receiver, run};
use crate::support;
use crate::support::json::{Value, parse};

/// An author on its own machine: a seed, and the key id it signs under.
struct Author {
    id: String,
    /// `true`: `PRIKK_AUTHOR_KEY_ID` names the id. `false`: the key-id file `key generate` wrote beside the seed does.
    named_by_env: bool,
    seed: PathBuf,
    /// What `prikk key public --role author` prints on the author's machine.
    public_key: String,
}

impl Author {
    /// An id chosen by hand, which is not a prefix of the key.
    fn hand_chosen(id: &str, byte: u8) -> Author {
        let seed = support::seed_file(&support::hex(&[byte; 32]));
        let mut author = Author {
            id: id.to_string(),
            named_by_env: true,
            seed,
            public_key: String::new(),
        };
        author.public_key = author.key_public();
        assert!(!author.public_key.starts_with(id));
        author
    }

    /// The id `key generate` derives (`ed25519-<the first digits of the key>`), written beside the seed. `#[cfg(unix)]`: it runs `key generate --role author --out`, which refuses on
    /// Windows (*`--out` does not write a seed to a file on Windows*; without `--out`, `--role` is refused too).
    #[cfg(unix)]
    fn generated() -> Author {
        let dir = support::unique_repo("k1-generated");
        let seed = dir.join("author.seed");
        let made = support::prikk(&dir)
            .args(["key", "generate", "--role", "author", "--out"])
            .arg(&seed)
            .output()
            .unwrap();
        support::ok(&made, "key generate");
        let said = out(&made);
        let line = |label: &str| -> String {
            said.lines()
                .find_map(|line| line.strip_prefix(label))
                .unwrap_or_else(|| panic!("{label} in {said}"))
                .split_whitespace()
                .next()
                .unwrap()
                .to_string()
        };
        let author = Author {
            id: line("key id: "),
            named_by_env: false,
            seed,
            public_key: line("public key: "),
        };
        assert_eq!(author.public_key, author.key_public());
        assert!(author.id.starts_with("ed25519-"));
        author
    }

    fn command(&self, repo: &Path) -> Command {
        let mut command = support::prikk(repo);
        command.env("PRIKK_AUTHOR_SEED_FILE", &self.seed);
        if self.named_by_env {
            command.env("PRIKK_AUTHOR_KEY_ID", &self.id);
        }
        command
    }

    /// `prikk key public --role author`: the key the author reads on its own machine.
    fn key_public(&self) -> String {
        let dir = support::unique_repo("k1-key-public");
        let printed = self
            .command(&dir)
            .args(["key", "public", "--role", "author"])
            .output()
            .unwrap();
        support::ok(&printed, "key public");
        out(&printed)
            .lines()
            .find_map(|line| line.strip_prefix("public key: "))
            .unwrap()
            .trim()
            .to_string()
    }

    /// Write `path`, commit it as this author on `heads/main`, and (with `seal`) seal it.
    fn generation(&self, repo: &Path, path: &str, seal: bool) {
        std::fs::write(repo.join(path), format!("{path} by {}\n", self.id)).unwrap();
        support::ok(
            &self
                .command(repo)
                .args(["commit", "--ref", "heads/main", "-m", path])
                .output()
                .unwrap(),
            "commit",
        );
        if seal {
            support::ok(&support::seal(repo, "heads/main"), "seal");
        }
    }
}

/// A repository on the author's machine with one sealed patch.
fn sender_of(author: &Author, tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    author.generation(&repo, "a.txt", true);
    repo
}

/// `sender`'s `heads/main` for `receiver`, accepted there: the way a patch arrives from another machine.
fn deliver(sender: &Path, receiver: &Path) -> Output {
    let artifact = build(
        sender,
        receiver,
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
        "x.bin",
    );
    run(
        receiver,
        &[
            "sync",
            "accept",
            artifact.to_str().unwrap(),
            "--format",
            "json",
        ],
    )
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn list_text(repo: &Path) -> Output {
    run(repo, &["trust", "author", "list"])
}

fn list_json(repo: &Path) -> Value {
    let listed = run(repo, &["trust", "author", "list", "--format", "json"]);
    assert_eq!(listed.status.code(), Some(0), "{}", text(&listed));
    parse(&out(&listed))
}

/// The first pending patch's id.
fn pending_patch(repo: &Path) -> (String, Value) {
    let pending = parse(&out(&run(repo, &["sync", "pending", "--format", "json"])));
    let patch = pending.get("patches").as_array()[0].clone();
    (patch.get("patch_id").as_str().to_string(), patch)
}

/// The author line of `show <patch>`.
fn show_line(repo: &Path, patch_id: &str) -> String {
    let shown = text(&run(repo, &["show", patch_id]));
    shown
        .lines()
        .find(|line| line.starts_with("author "))
        .unwrap_or_else(|| panic!("an author line in {shown}"))
        .to_string()
}

/// The out-of-band check: the key the author prints is the key the receiver prints, on every surface.
fn walk_the_out_of_band_check(author: &Author, tag: &str) {
    let sender = sender_of(author, &format!("{tag}-sender"));
    let receiver = receiver(&format!("{tag}-receiver"));
    let accepted = deliver(&sender, &receiver);
    support::ok(&accepted, "sync accept");
    let wanted = &author.public_key;

    // `sync accept --format json`.
    let accept = parse(&out(&accepted));
    let signature = accept.get("author_signatures").as_array()[0].get("signature");
    assert_eq!(signature.get("outcome").as_str(), "sound");
    assert_eq!(signature.get("key_id").as_str(), author.id);
    assert_eq!(signature.get("public_key").as_str(), wanted);

    // `trust author list`, text and JSON.
    let listing = text(&list_text(&receiver));
    assert!(
        listing.contains(&format!("  {}  {wanted}\n", author.id)),
        "{listing}"
    );
    let json = list_json(&receiver);
    assert_eq!(json.get("schema_version").as_str(), "trust-author-list-v1");
    let keys = json.get("keys").as_array();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].get("key_id").as_str(), author.id);
    assert_eq!(keys[0].get("public_keys").as_array().len(), 1);
    assert_eq!(keys[0].get("public_keys").as_array()[0].as_str(), wanted);

    // `sync pending --format json`, and `show` of the patch in text and JSON.
    let (patch_id, patch) = pending_patch(&receiver);
    assert_eq!(patch.get("author").get("outcome").as_str(), "sound");
    assert_eq!(patch.get("author").get("public_key").as_str(), wanted);
    assert_eq!(
        show_line(&receiver, &patch_id),
        format!("author {} (sound), key {wanted}", author.id)
    );
    let shown = parse(&out(&run(
        &receiver,
        &["show", &patch_id, "--format", "json"],
    )));
    assert_eq!(
        shown.get("patches").as_array()[0]
            .get("author")
            .get("public_key")
            .as_str(),
        wanted
    );

    // The author's own repository, `status --format json` of a queued patch: the same key on the machine that made it.
    author.generation(&sender, "b.txt", false);
    let status = parse(&out(&run(&sender, &["status", "--format", "json"])));
    let queued = &status.get("queue").get("patches").as_array()[0];
    assert_eq!(queued.get("author").get("public_key").as_str(), wanted);
}

#[test]
fn the_key_the_author_prints_is_the_key_the_receiver_prints_with_an_id_chosen_by_hand() {
    walk_the_out_of_band_check(&Author::hand_chosen("k1-hand-chosen-id", 0x5b), "k1-hand");
}

/// `#[cfg(unix)]`: the id comes from `key generate --role author --out`, which refuses on Windows (*`--out` does not write a seed to a file on Windows*), as in `j3d_authoring_and_delivery.rs`'s
/// `key_generate_prints_the_next_steps…`. **The out-of-band walk still runs on Windows,** through the hand-chosen-id test above, which writes its seed itself.
#[cfg(unix)]
#[test]
fn the_key_the_author_prints_is_the_key_the_receiver_prints_with_the_id_key_generate_derives() {
    walk_the_out_of_band_check(&Author::generated(), "k1-derived");
}

/// `null` where nothing is recorded, with the words; an empty list exits 0 in every format and says there is nothing; a format-7 repository that has authored lists its key.
#[test]
fn nothing_recorded_reads_null_and_an_empty_list_exits_zero_in_every_format() {
    let author = Author::hand_chosen("k1-unrecorded", 0x5c);
    let sender = sender_of(&author, "k1-null-sender");
    let receiver = receiver("k1-null-receiver");
    support::ok(&deliver(&sender, &receiver), "sync accept");
    // The key material is gone (a repository of before the container existed reads the same).
    let layout = prikk_store::RepositoryLayout::open(&receiver).unwrap();
    std::fs::remove_file(layout.author_key_container_path()).unwrap();

    let (patch_id, patch) = pending_patch(&receiver);
    assert_eq!(patch.get("author").get("outcome").as_str(), "unverifiable");
    assert!(patch.get("author").get("public_key").is_null());
    assert_eq!(
        show_line(&receiver, &patch_id),
        "author k1-unrecorded (unverifiable), key not recorded here"
    );
    let shown = parse(&out(&run(
        &receiver,
        &["show", &patch_id, "--format", "json"],
    )));
    assert!(
        shown.get("patches").as_array()[0]
            .get("author")
            .get("public_key")
            .is_null()
    );
    let listed = list_text(&receiver);
    assert_eq!(listed.status.code(), Some(0));
    assert!(
        text(&listed)
            .lines()
            .any(|line| line == "no author keys are recorded here"),
        "{}",
        text(&listed)
    );
    assert!(list_json(&receiver).get("keys").as_array().is_empty());

    // Every format says the same: a format-7 repository with nothing recorded, then one that has authored.
    let old = support::unique_repo("k1-format-7");
    support::init_at_format(&old, 7);
    let none = list_text(&old);
    assert_eq!(none.status.code(), Some(0), "{}", text(&none));
    assert!(text(&none).contains("no author keys are recorded here"));
    assert!(list_json(&old).get("keys").as_array().is_empty());
    author.generation(&old, "a.txt", false);
    let some = text(&list_text(&old));
    assert!(
        some.contains(&format!("  k1-unrecorded  {}\n", author.public_key)),
        "{some}"
    );
    let status = parse(&out(&run(&old, &["status", "--format", "json"])));
    assert_eq!(
        status.get("queue").get("patches").as_array()[0]
            .get("author")
            .get("public_key")
            .as_str(),
        author.public_key
    );
}

/// An import from a bundle or an archive, as the receiver (it holds and signs with the fixed maintainer key).
fn as_receiver(repo: &Path, args: &[&str]) -> Output {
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

/// **The list's order is the key id's, stable across runs, and it holds an id recorded through each of the four ways in:** a local commit, `sync accept`, `bundle import`
/// and `archive import` (ids chosen so that no way's order is the id order).
#[test]
fn the_listing_is_in_key_id_order_and_holds_every_way_a_key_is_recorded() {
    let local = Author::hand_chosen("k1-d-local", 0x71);
    let by_sync = Author::hand_chosen("k1-b-sync", 0x72);
    let by_bundle = Author::hand_chosen("k1-c-bundle", 0x73);
    let by_archive = Author::hand_chosen("k1-a-archive", 0x74);
    let receiver = receiver("k1-order-receiver");
    local.generation(&receiver, "local.txt", true);
    assert_eq!(list_json(&receiver).get("keys").as_array().len(), 1);

    support::ok(
        &deliver(&sender_of(&by_sync, "k1-order-sync"), &receiver),
        "sync accept",
    );

    let bundle_sender = sender_of(&by_bundle, "k1-order-bundle");
    let bundle = std::env::temp_dir().join(format!("k1-order-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(&bundle_sender)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&bundle)
            .output()
            .unwrap(),
        "bundle export",
    );
    support::ok(
        &as_receiver(
            &receiver,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "bundle import",
    );

    let archive_sender = sender_of(&by_archive, "k1-order-archive");
    let archive =
        std::env::temp_dir().join(format!("k1-order-{}.parchive", support::unique_suffix()));
    support::ok(
        &support::prikk(&archive_sender)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    support::ok(
        // The bundle already landed a `heads/main` of another history at the received pointer this archive's would replace.
        &as_receiver(
            &receiver,
            &[
                "archive",
                "import",
                archive.to_str().unwrap(),
                "--allow-non-fast-forward",
            ],
        ),
        "archive import",
    );

    let expected: Vec<(&str, &str)> = vec![
        ("k1-a-archive", &by_archive.public_key),
        ("k1-b-sync", &by_sync.public_key),
        ("k1-c-bundle", &by_bundle.public_key),
        ("k1-d-local", &local.public_key),
    ];
    let json = list_json(&receiver);
    let listed: Vec<(String, Vec<String>)> = json
        .get("keys")
        .as_array()
        .iter()
        .map(|entry| {
            (
                entry.get("key_id").as_str().to_string(),
                entry
                    .get("public_keys")
                    .as_array()
                    .iter()
                    .map(|key| key.as_str().to_string())
                    .collect(),
            )
        })
        .collect();
    let wanted: Vec<(String, Vec<String>)> = expected
        .iter()
        .map(|(id, key)| (id.to_string(), vec![key.to_string()]))
        .collect();
    assert_eq!(listed, wanted);
    // Stable: the same bytes every run, in both forms; the text has one line per key, in the same order.
    let first = out(&list_text(&receiver));
    assert_eq!(first, out(&list_text(&receiver)));
    let lines: Vec<&str> = first.lines().skip(1).collect();
    assert_eq!(
        lines,
        expected
            .iter()
            .map(|(id, key)| format!("  {id}  {key}"))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        out(&run(
            &receiver,
            &["trust", "author", "list", "--format", "json"]
        )),
        out(&run(
            &receiver,
            &["trust", "author", "list", "--format", "json"]
        ))
    );
}

/// Every file and directory under `.prikk`, lock files and caches included.
fn tree_bytes(repo: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![repo.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.insert(path.clone(), Vec::new());
                stack.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// **`trust author list` writes nothing:** the tree under `.prikk` is the same before and after, in both forms and in a damaged store that refuses it. **Red control**
/// (`red-controls-k1.txt`, P5): a listing that writes a file under `.prikk` turns this red.
#[test]
fn the_listing_writes_nothing() {
    let author = Author::hand_chosen("k1-writes-nothing", 0x75);
    let repo = sender_of(&author, "k1-writes-nothing");
    let before = tree_bytes(&repo);
    support::ok(&list_text(&repo), "list");
    support::ok(
        &run(&repo, &["trust", "author", "list", "--format", "json"]),
        "list json",
    );
    assert_eq!(before, tree_bytes(&repo));
    // A refused listing writes nothing either.
    let path = prikk_store::RepositoryLayout::open(&repo)
        .unwrap()
        .author_key_container_path();
    let mut bytes = std::fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 0xff;
    std::fs::write(&path, &bytes).unwrap();
    let before = tree_bytes(&repo);
    assert_eq!(list_text(&repo).status.code(), Some(1));
    assert_eq!(before, tree_bytes(&repo));
}

/// `trust author` with anything but `list` is a usage error naming `list`; `trust` says what the command is for in `help`.
#[test]
fn trust_author_takes_list_and_nothing_else() {
    let repo = receiver("k1-usage");
    for args in [
        vec!["trust", "author"],
        vec!["trust", "author", "show"],
        vec!["trust", "author", "list", "--nope"],
        vec!["trust", "author", "list", "--format", "xml"],
    ] {
        let refused = run(&repo, &args);
        assert_eq!(
            refused.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&refused)
        );
        assert!(
            text(&refused).contains("trust author list"),
            "{args:?}: {}",
            text(&refused)
        );
    }
    let help = text(&run(&repo, &["help"]));
    assert!(
        help.contains("Trust maintainer keys; list or retire author keys"),
        "{help}"
    );
    let trust_help = text(&run(&repo, &["trust", "--help"]));
    assert!(
        trust_help.contains("prikk trust author list [--format json]"),
        "{trust_help}"
    );
}

/// What the `unreadable` author text says to do: the way out walked in `verify_and_doctor/k1fix_a_damaged_small_container_names_a_way_out_that_works.rs`.
const UNREADABLE_WAY_OUT: &str = "the author keys recorded here cannot be read (a damaged entry); restore this repository's `.prikk/` from a backup taken before the damage, or, in a new repository that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`), run `prikk archive import <archive> --adopt` on an earlier archive";

/// The container of `repo`'s author keys.
fn container(repo: &Path) -> PathBuf {
    prikk_store::RepositoryLayout::open(repo)
        .unwrap()
        .author_key_container_path()
}

/// The author block of the one queued patch, `status --format json`.
fn queued_author(repo: &Path) -> Value {
    let status = parse(&out(&run(repo, &["status", "--format", "json"])));
    status.get("queue").get("patches").as_array()[0]
        .get("author")
        .clone()
}

fn queued_patch_id(repo: &Path) -> String {
    let status = parse(&out(&run(repo, &["status", "--format", "json"])));
    status.get("queue").get("patches").as_array()[0]
        .get("patch_id")
        .as_str()
        .to_string()
}

/// **The rows of the table in `json.md`, each read where it can be made**, by the same fixture in `status`, `show` and the listing:
/// * one key recorded and a signature that does not verify against it: `invalid` with that key, which is the one to compare;
/// * two different keys recorded for the id (the legacy state, made by joining two repositories' containers): `invalid` with `null`, and the listing holds both in one entry.
///
/// **Red controls** (`red-controls-k1.txt`): the first recorded key printed for the two-keys state (P2), and one entry per (id, key) pair in the listing (P6), each turn this red.
#[test]
fn an_invalid_author_prints_the_one_key_to_compare_and_two_keys_print_none() {
    let author = Author::hand_chosen("k1-same-id", 0x81);
    let other = Author::hand_chosen("k1-same-id", 0x82);
    assert_ne!(author.public_key, other.public_key);
    let repo = support::unique_repo("k1-invalid");
    support::init(&repo);
    author.generation(&repo, "a.txt", false);
    let own = std::fs::read(container(&repo)).unwrap();

    // The key recorded for the id is another's (a container joined from a repository where the id meant that key): one key, and the signature does not verify against it.
    let elsewhere = support::unique_repo("k1-invalid-elsewhere");
    support::init(&elsewhere);
    other.generation(&elsewhere, "a.txt", false);
    let other_container = std::fs::read(container(&elsewhere)).unwrap();
    std::fs::write(container(&repo), &other_container).unwrap();
    let block = queued_author(&repo);
    assert_eq!(block.get("outcome").as_str(), "invalid");
    assert_eq!(block.get("key_id").as_str(), "k1-same-id");
    assert_eq!(block.get("public_key").as_str(), other.public_key);
    let patch_id = queued_patch_id(&repo);
    assert_eq!(
        show_line(&repo, &patch_id),
        format!("author k1-same-id (invalid), key {}", other.public_key)
    );

    // Two different keys recorded for the id.
    let mut both = own.clone();
    both.extend_from_slice(&other_container);
    std::fs::write(container(&repo), &both).unwrap();
    let block = queued_author(&repo);
    assert_eq!(block.get("outcome").as_str(), "invalid");
    assert!(
        block.get("public_key").is_null(),
        "no key is chosen for an id that holds two"
    );
    let line = show_line(&repo, &patch_id);
    assert!(
        line.starts_with("author k1-same-id (invalid), two different keys are recorded for this id: compare each with `prikk key public --role author`"),
        "{line}"
    );
    assert!(line.contains("`prikk trust author list` shows both"));
    // The listing: one entry for the id, both keys sorted, and the two text lines marked, with the sentence once.
    let json = list_json(&repo);
    let keys = json.get("keys").as_array();
    assert_eq!(keys.len(), 1, "an id is one entry");
    let mut wanted = vec![author.public_key.clone(), other.public_key.clone()];
    wanted.sort();
    let listed: Vec<String> = keys[0]
        .get("public_keys")
        .as_array()
        .iter()
        .map(|key| key.as_str().to_string())
        .collect();
    assert_eq!(listed, wanted);
    let listing = text(&list_text(&repo));
    assert_eq!(
        listing.matches("(two keys recorded for this id)").count(),
        2,
        "{listing}"
    );
    assert_eq!(
        listing
            .matches("two different keys are recorded for an id marked above")
            .count(),
        1,
        "{listing}"
    );
    // The same key recorded twice is one key.
    let mut twice = own.clone();
    twice.extend_from_slice(&own);
    std::fs::write(container(&repo), &twice).unwrap();
    let block = queued_author(&repo);
    assert_eq!(block.get("outcome").as_str(), "sound");
    assert_eq!(block.get("public_key").as_str(), author.public_key);
    assert_eq!(
        list_json(&repo).get("keys").as_array()[0]
            .get("public_keys")
            .as_array()
            .len(),
        1
    );
}

/// **A damaged store is `unreadable`, never `invalid`, and the listing refuses it with the same store's sentence** (in `status`, `show`, `sync pending` and the listing);
/// **a torn tail is neither**: the entries before it are whole. A delivery is refused in that state, as before. **Red controls** (`red-controls-k1.txt`): the damaged store folded
/// back into `invalid` (P3); the listing tolerating a damaged entry (P4).
#[test]
fn a_damaged_store_is_unreadable_and_a_torn_tail_is_neither() {
    let author = Author::hand_chosen("k1-damaged", 0x83);
    let sender = sender_of(&author, "k1-damaged-sender");
    let receiver = receiver("k1-damaged-receiver");
    support::ok(&deliver(&sender, &receiver), "sync accept");
    author.generation(&receiver, "q.txt", false);
    let (patch_id, _) = pending_patch(&receiver);
    let queued_id = queued_patch_id(&receiver);
    let sound = std::fs::read(container(&receiver)).unwrap();

    // A torn tail (an append cut short): everything reads as before, and the listing lists.
    let mut torn = sound.clone();
    torn.extend_from_slice(&sound[..sound.len() / 2]);
    std::fs::write(container(&receiver), &torn).unwrap();
    assert_eq!(queued_author(&receiver).get("outcome").as_str(), "sound");
    let listed = list_text(&receiver);
    assert_eq!(listed.status.code(), Some(0), "{}", text(&listed));
    assert!(text(&listed).contains(&author.public_key));

    // A damaged entry.
    let mut damaged = sound.clone();
    *damaged.last_mut().unwrap() ^= 0xff;
    std::fs::write(container(&receiver), &damaged).unwrap();
    for block in [
        queued_author(&receiver),
        pending_patch(&receiver).1.get("author").clone(),
    ] {
        assert_eq!(block.get("outcome").as_str(), "unreadable");
        assert_eq!(block.get("key_id").as_str(), "k1-damaged");
        assert!(block.get("public_key").is_null());
    }
    let shown = parse(&out(&run(
        &receiver,
        &["show", &patch_id, "--format", "json"],
    )));
    assert_eq!(
        shown.get("patches").as_array()[0]
            .get("author")
            .get("outcome")
            .as_str(),
        "unreadable"
    );
    for id in [&patch_id, &queued_id] {
        assert_eq!(
            show_line(&receiver, id),
            format!("author k1-damaged (unreadable), {UNREADABLE_WAY_OUT}")
        );
    }
    let refused = list_text(&receiver);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        text(&refused).contains("author key container has a damaged entry"),
        "{}",
        text(&refused)
    );
    // `verify` fails over the same damage (its own sentence names the same way out, and not `doctor`).
    let verified = run(&receiver, &["verify"]);
    assert_eq!(verified.status.code(), Some(1));
    // A delivery is refused here: it prints no `unreadable` outcome, before or after K1.
    let other = Author::hand_chosen("k1-damaged-other", 0x84);
    let delivery = deliver(&sender_of(&other, "k1-damaged-other-sender"), &receiver);
    assert_eq!(delivery.status.code(), Some(1), "{}", text(&delivery));
    assert!(text(&delivery).contains("author key container has a damaged entry"));
}

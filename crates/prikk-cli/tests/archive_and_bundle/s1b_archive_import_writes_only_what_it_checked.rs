//! 0.68.0 Series 1b: `archive import` writes only what its check read. A file that changes between the check and a write is refused, naming the section
//! ("the archive changed while it was being imported"), and the refusal cuts the import back by itself: the store as it was, the journal emptied, the next
//! ordinary writer working, with nothing typed by the user. External review 084 §3.2 (`hand-archive-swap.sh`) is the same race, driven from outside.
//!
//! Real processes: `archive import` is stopped by `prikk-store`'s `test-support` hooks (`PRIKK_TEST_PAUSE_AFTER_FIRST_ARCHIVE_OBJECT_WRITE`,
//! `PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_STAGE_3`, `PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_SELF_CUT`; in no shipped build), the archive file is changed in place under
//! it (one bit, at an offset), and the import is released. The property at every offset and window: the import either refuses (the store is byte-equal to
//! before, the journal empty, a `commit` works) or completes over the store the honest import makes -- never a store written from the changed bytes.
//!
//! Unix-only: the kill row needs `SIGKILL` (as `rfc155_part_ib2_real_kill.rs`).
#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use prikk_store::MaintainerSigner as _;
use std::collections::BTreeMap;
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

const RECEIVER_KEY_ID: &str = "s1b-receiver";
const RECEIVER_SEED: [u8; 32] = [0x1b; 32];

const AFTER_FIRST_WRITE: &str = "PRIKK_TEST_PAUSE_AFTER_FIRST_ARCHIVE_OBJECT_WRITE";
const BEFORE_STAGE_3: &str = "PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_STAGE_3";
const BEFORE_SELF_CUT: &str = "PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_SELF_CUT";

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn as_receiver(repo: &Path) -> std::process::Command {
    let mut command = support::prikk(repo);
    command.env("PRIKK_MAINTAINER_KEY_ID", RECEIVER_KEY_ID).env(
        "PRIKK_MAINTAINER_SEED_FILE",
        support::seed_file(&support::hex(&RECEIVER_SEED)),
    );
    command
}

/// A receiver that trusts the sender's key and its own: what `--adopt` needs.
fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    let signer =
        prikk_store::Ed25519MaintainerSigner::from_seed(RECEIVER_KEY_ID, &RECEIVER_SEED).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                RECEIVER_KEY_ID,
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "trust the receiver's key",
    );
    repo
}

/// One archive of a sender with three sealed generations (several object sections, a ref log, pointers).
fn archive_of_a_sender(tag: &str) -> PathBuf {
    let sender = support::unique_repo(tag);
    support::init(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"one\ntwo\nthree\n", "one");
    support::generation(&sender, "heads/main", "b.txt", b"two\n", "two");
    support::generation(
        &sender,
        "heads/main",
        "a.txt",
        b"one\ntwo edited\nthree\n",
        "three",
    );
    let archive = std::env::temp_dir().join(format!("s1b-{}.parchive", support::unique_suffix()));
    support::ok(
        &support::prikk(&sender)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let _ = std::fs::remove_dir_all(&sender);
    archive
}

/// The store's bytes by path relative to the repository, without what a cancel changes on purpose and documents: the journal file (present and
/// empty afterwards where it was absent), the recovery log (the cut's saved copy of the bytes it cut), and locks.
fn store(repo: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    support::store_bytes(repo)
        .into_iter()
        .filter(|(path, _)| {
            let name = path.file_name().and_then(|name| name.to_str());
            let parent = path
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str());
            !(name == Some("journal") && parent == Some("import"))
                && !(name == Some("log") && parent == Some("recovery"))
        })
        .map(|(path, bytes)| (path.strip_prefix(repo).unwrap().to_path_buf(), bytes))
        .collect()
}

fn journal_is_empty(repo: &Path) -> bool {
    std::fs::metadata(repo.join(".prikk/import/journal")).map_or(true, |meta| meta.len() == 0)
}

fn wait_for(path: &Path, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !path.exists() {
        assert!(Instant::now() < deadline, "never reached {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn change_one_bit(archive: &Path, offset: u64) {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(archive)
        .unwrap();
    file.seek(SeekFrom::Start(offset)).unwrap();
    let mut byte = [0u8];
    std::io::Read::read_exact(&mut file, &mut byte).unwrap();
    file.seek(SeekFrom::Start(offset)).unwrap();
    file.write_all(&[byte[0] ^ 0x01]).unwrap();
    file.sync_all().unwrap();
}

struct Held {
    output: Output,
    go: PathBuf,
}

/// Imports `archive` into `repo`, held at `pause`; while held, one bit of the archive at `offset` is changed (`None`: nothing is); then released.
fn import_changed_while_held(
    repo: &Path,
    archive: &Path,
    pause: &str,
    offset: Option<u64>,
    adopt: bool,
    json: bool,
) -> Held {
    let go = std::env::temp_dir().join(format!("s1b-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let mut command = as_receiver(repo);
    command
        .env(pause, &go)
        .args(["archive", "import"])
        .arg(archive);
    if adopt {
        command.arg("--adopt");
    }
    if json {
        command.args(["--format", "json"]);
    }
    let child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for(&waiting, pause);
    if let Some(offset) = offset {
        change_one_bit(archive, offset);
    }
    std::fs::write(&go, b"go").unwrap();
    let output = child.wait_with_output().unwrap();
    Held { output, go }
}

fn honest_store_and_offsets(archive: &Path, adopt: bool) -> (BTreeMap<PathBuf, Vec<u8>>, u64) {
    let honest = receiver("s1b-honest");
    let mut command = as_receiver(&honest);
    command.args(["archive", "import"]).arg(archive);
    if adopt {
        command.arg("--adopt");
    }
    support::ok(&command.output().unwrap(), "the honest import");
    let bytes = store(&honest);
    let _ = std::fs::remove_dir_all(&honest);
    (bytes, std::fs::metadata(archive).unwrap().len())
}

/// The property, at one window, over offsets spread through the file (sections and trailer alike).
fn at_every_offset_the_import_refuses_cleanly_or_makes_the_honest_store(
    pause: &str,
    adopt: bool,
    something_reads_the_file_there: bool,
) {
    let archive = archive_of_a_sender("s1b-sweep-sender");
    let (honest_store, length) = honest_store_and_offsets(&archive, adopt);
    let pristine = {
        let repo = receiver("s1b-pristine");
        let bytes = store(&repo);
        let _ = std::fs::remove_dir_all(&repo);
        bytes
    };
    let original = std::fs::read(&archive).unwrap();
    let (mut refused, mut completed, mut tied) = (0, 0, 0);
    let step = (length / 40).max(1);
    let mut offset = 0;
    while offset < length {
        let repo = receiver("s1b-dest");
        let held = import_changed_while_held(&repo, &archive, pause, Some(offset), adopt, false);
        let said = text(&held.output);
        let after = store(&repo);
        assert!(
            journal_is_empty(&repo),
            "{pause} offset {offset}: a journal is left behind: {said}"
        );
        if held.output.status.success() {
            completed += 1;
            assert_eq!(
                after, honest_store,
                "{pause} offset {offset}: the import finished over a store the honest import does not make"
            );
        } else {
            refused += 1;
            if said.contains("changed while it was being imported") {
                tied += 1;
                assert!(
                    said.contains("nothing was kept"),
                    "{pause} offset {offset}: {said}"
                );
            }
            assert_eq!(
                after, pristine,
                "{pause} offset {offset}: a refused import left the store changed: {said}"
            );
            // The next ordinary writer works.
            std::fs::write(repo.join("after.txt"), b"after\n").unwrap();
            support::ok(
                &support::commit(&repo, "heads/s1b-after", "after"),
                "a writer after the refusal",
            );
        }
        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_file(&held.go);
        std::fs::write(&archive, &original).unwrap();
        offset += step;
    }
    if something_reads_the_file_there {
        assert!(
            refused > 0 && tied > 0,
            "{pause}: no offset was refused by the tie ({refused} refused)"
        );
    }
    assert!(
        completed > 0,
        "{pause}: no offset was harmless ({completed} completed)"
    );
    let _ = std::fs::remove_file(&archive);
}

#[test]
fn a_change_after_the_first_object_write_is_refused_and_cut_back_or_harmless() {
    at_every_offset_the_import_refuses_cleanly_or_makes_the_honest_store(
        AFTER_FIRST_WRITE,
        false,
        true,
    );
}

/// Without `--adopt`, stage 3 reads nothing of the file (the landing plan was read before the journal): a change there is held to the same property,
/// and is harmless because nothing is left to read it.
#[test]
fn a_change_before_stage_3_of_a_plain_import_is_harmless_or_refused_and_cut_back() {
    at_every_offset_the_import_refuses_cleanly_or_makes_the_honest_store(
        BEFORE_STAGE_3,
        false,
        false,
    );
}

#[test]
fn a_change_before_stage_3_of_an_adopting_import_is_refused_and_cut_back_or_harmless() {
    at_every_offset_the_import_refuses_cleanly_or_makes_the_honest_store(
        BEFORE_STAGE_3,
        true,
        true,
    );
}

/// The control: held at each window and not changed, the import exits 0 and makes the store the unheld import makes.
#[test]
fn an_unchanged_archive_imports_as_it_always_did() {
    let archive = archive_of_a_sender("s1b-control-sender");
    for adopt in [false, true] {
        let (honest_store, _) = honest_store_and_offsets(&archive, adopt);
        for pause in [AFTER_FIRST_WRITE, BEFORE_STAGE_3] {
            let repo = receiver("s1b-control");
            let held = import_changed_while_held(&repo, &archive, pause, None, adopt, false);
            assert_eq!(held.output.status.code(), Some(0), "{}", text(&held.output));
            assert_eq!(store(&repo), honest_store, "{pause}, adopt {adopt}");
            support::ok(
                &as_receiver(&repo).arg("verify").output().unwrap(),
                "verify",
            );
            let _ = std::fs::remove_dir_all(&repo);
        }
    }
    let _ = std::fs::remove_file(&archive);
}

/// A kill during the self-cut: the journal stays; the same `archive import` of the same (honest) file, or `doctor --cancel-import`, ends it.
#[test]
fn a_kill_during_the_self_cut_leaves_the_journal_and_either_way_out_ends_it() {
    let archive = archive_of_a_sender("s1b-kill-sender");
    let original = std::fs::read(&archive).unwrap();
    let pristine = {
        let repo = receiver("s1b-kill-pristine");
        let bytes = store(&repo);
        let _ = std::fs::remove_dir_all(&repo);
        bytes
    };
    let length = original.len() as u64;
    let step = (length / 40).max(1);
    let mut offset = 0;
    let mut killed = None;
    while offset < length {
        let repo = receiver("s1b-kill");
        let go_write = std::env::temp_dir().join(format!("s1b-gow-{}", support::unique_suffix()));
        let go_cut = std::env::temp_dir().join(format!("s1b-goc-{}", support::unique_suffix()));
        let mut waiting_write = go_write.clone().into_os_string();
        waiting_write.push(".waiting");
        let mut waiting_cut = go_cut.clone().into_os_string();
        waiting_cut.push(".waiting");
        let mut child = as_receiver(&repo)
            .env(AFTER_FIRST_WRITE, &go_write)
            .env(BEFORE_SELF_CUT, &go_cut)
            .args(["archive", "import"])
            .arg(&archive)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        wait_for(Path::new(&waiting_write), AFTER_FIRST_WRITE);
        change_one_bit(&archive, offset);
        std::fs::write(&go_write, b"go").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let reached_the_cut = loop {
            if Path::new(&waiting_cut).exists() {
                break true;
            }
            if child.try_wait().unwrap().is_some() {
                break false;
            }
            assert!(Instant::now() < deadline, "neither the cut nor the end");
            std::thread::sleep(Duration::from_millis(5));
        };
        if reached_the_cut {
            child.kill().unwrap();
            let _ = child.wait();
            killed = Some(repo);
            break;
        }
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::write(&archive, &original).unwrap();
        offset += step;
    }
    let repo = killed.expect("some offset is refused after the first write");
    std::fs::write(&archive, &original).unwrap();

    let doctor = support::prikk(&repo).arg("doctor").output().unwrap();
    let doctor_text = text(&doctor);
    assert!(
        doctor_text.contains("PRIKK-DOCTOR-INTERRUPTED-IMPORT"),
        "the kill left the journal: {doctor_text}"
    );
    let start = doctor_text.find("(id ").unwrap() + "(id ".len();
    let id = doctor_text[start..start + doctor_text[start..].find(')').unwrap()].to_string();
    // A real kill leaves real lock files: clear them as `doctor` says to.
    let listing = support::prikk(&repo).arg("unlock").output().unwrap();
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    for lock in listing.lines().filter(|line| line.starts_with('/')) {
        support::ok(
            &support::prikk(&repo)
                .args(["unlock", "--lock", lock, "--yes"])
                .output()
                .unwrap(),
            "unlock",
        );
    }

    // Way out 1: the same import of the same file.
    let again = receiver("s1b-kill-copy-a");
    std::fs::remove_dir_all(again.join(".prikk")).unwrap();
    std::fs::create_dir_all(again.join(".prikk")).unwrap();
    support::copy_dir_recursive(&repo.join(".prikk"), &again.join(".prikk"));
    let finished = as_receiver(&again)
        .args(["archive", "import"])
        .arg(&archive)
        .output()
        .unwrap();
    assert_eq!(finished.status.code(), Some(0), "{}", text(&finished));
    assert!(journal_is_empty(&again));
    support::ok(
        &as_receiver(&again).arg("verify").output().unwrap(),
        "verify",
    );

    // Way out 2: `doctor --cancel-import`.
    support::ok(
        &support::prikk(&repo)
            .args(["doctor", "--cancel-import", &id])
            .output()
            .unwrap(),
        "cancel-import",
    );
    assert!(journal_is_empty(&repo));
    assert_eq!(store(&repo), pristine, "the store as it was");

    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&again);
    let _ = std::fs::remove_file(&archive);
}

/// 0.68.0 Series 1c part 0: the id the tie's refusal carries in `--format json` is `refused`, as every `archive import` input refusal without an id of its
/// own does (`importer_refusal_id` gives `Integrity` none): the repository is not called damaged. Pinned, so a change of id is a decision and not an accident.
#[test]
fn the_tie_refusal_is_refused_in_json() {
    let archive = archive_of_a_sender("s1b-json-sender");
    let original = std::fs::read(&archive).unwrap();
    let length = original.len() as u64;
    let mut seen = false;
    let mut offset = 0;
    while offset < length && !seen {
        let repo = receiver("s1b-json");
        let held = import_changed_while_held(
            &repo,
            &archive,
            AFTER_FIRST_WRITE,
            Some(offset),
            false,
            true,
        );
        let said = String::from_utf8_lossy(&held.output.stdout).into_owned();
        if said.contains("changed while it was being imported") {
            seen = true;
            assert_eq!(held.output.status.code(), Some(1), "{}", text(&held.output));
            let value = support::json::parse(&said);
            assert_eq!(value.get("schema_version").as_str(), "refusal-v1", "{said}");
            assert_eq!(value.get("command").as_str(), "archive-import", "{said}");
            assert_eq!(value.get("refusal").as_str(), "refused", "{said}");
            assert!(
                value.get("message").as_str().contains("nothing was kept"),
                "{said}"
            );
        }
        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_file(&held.go);
        std::fs::write(&archive, &original).unwrap();
        offset += (length / 40).max(1);
    }
    assert!(seen, "no offset was refused by the tie");
    let _ = std::fs::remove_file(&archive);
}

//! RFC 154 §6, 0.70.0 Part 2, through the compiled binary: `bundle import --adopt` of a bundle that carries the sender's own signed ref-log
//! records (`bundle export --with-ref-log`) **advances an existing branch**, published by those records, unchanged, with no seed read.
//!
//! The case table (what the import does with a delivery of `heads/main` when the receiver already holds `heads/main`):
//!
//! | the delivery | result |
//! |---|---|
//! | extends the local tip, every new state and every record signed by an adopted key | **advanced**: the new states are published by the sender's records; the worktree is written; `verify` 0 |
//! | the local branch already holds its tip | nothing to adopt; no `remotes/` pointer written |
//! | the local branch is ahead of it | lands under `remotes/`, says so |
//! | both advanced from a shared state | lands under `remotes/`, names both tips and the shared state |
//! | shares no state with it | lands under `remotes/`, says so |
//! | a new state signed by a key not adopted here | lands under `remotes/`, names the key and `trust maintainer add` |
//! | a record signed by a key not adopted here | lands under `remotes/`, names the key and `trust maintainer add` |
//! | unsealed work for the branch, or a dirty worktree | lands under `remotes/`; the local branch is untouched |
//! | the pointer leads the log by one, and the bundle carries that state's record | the record is written first, then the advance (a receiver with no key finishes it) |
//!
//! Each test names the perturbation that turns it red. Where a refusal is asserted, the local branch's pointer and log are compared byte for byte.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use prikk_store::MaintainerSigner as _;
use std::path::{Path, PathBuf};
use std::process::Output;

pub(super) const POINTER: &str = ".prikk/refs/containers/pointer-index-a.container";
pub(super) const LOG: &str = ".prikk/refs/containers/log-a.container";

pub(super) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

pub(super) fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_tree(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

const FILES: [(&str, &[u8]); 5] = [
    ("a.txt", b"one\n"),
    ("b.txt", b"two\n"),
    ("c.txt", b"three\n"),
    ("d.txt", b"four\n"),
    ("e.txt", b"five\n"),
];

/// A sender whose `heads/main` holds `generations` sealed states, one new file each.
pub(super) fn sender(tag: &str, generations: usize) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    for (path, content) in FILES.iter().take(generations) {
        support::generation(&repo, "heads/main", path, content, path);
    }
    repo
}

/// One more generation on the sender's `heads/main`, by file number `index` (0-based).
pub(super) fn grow(repo: &Path, index: usize) {
    let (path, content) = FILES[index];
    support::generation(repo, "heads/main", path, content, path);
}

pub(super) fn export_records(repo: &Path, tag: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("r154p2-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(repo)
            .args([
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--with-ref-log",
                "--output",
            ])
            .arg(&out)
            .output()
            .unwrap(),
        "bundle export --with-ref-log",
    );
    out
}

/// The sender adopts a second maintainer key (`key_id`, from `seed`), so it can seal or complete under it; the receivers do not.
pub(super) fn sender_adopts(repo: &Path, key_id: &str, seed: &[u8; 32]) {
    let signer = prikk_store::Ed25519MaintainerSigner::from_seed(key_id, seed).unwrap();
    support::ok(
        &support::prikk(repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                key_id,
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "the sender adopts a second key",
    );
}

/// A receiver with **no key of its own**: the sender's maintainer key is adopted, and nothing else is configured.
pub(super) fn keyless_receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

pub(super) fn import(repo: &Path, bundle: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["bundle", "import", "--input", bundle.to_str().unwrap()];
    args.extend_from_slice(extra);
    support::prikk(repo).args(args).output().unwrap()
}

pub(super) fn preview(repo: &Path, bundle: &Path, json: bool) -> Output {
    let mut args = vec![
        "bundle",
        "preview",
        "--input",
        bundle.to_str().unwrap(),
        "--adopt",
    ];
    if json {
        args.extend_from_slice(&["--format", "json"]);
    }
    support::prikk(repo).args(args).output().unwrap()
}

pub(super) fn verify(repo: &Path) -> Output {
    support::prikk(repo).arg("verify").output().unwrap()
}

/// How many blocks `log` shows for the current branch.
pub(super) fn blocks(repo: &Path) -> usize {
    let said = text(
        &support::prikk(repo)
            .args(["log", "--format", "json"])
            .output()
            .unwrap(),
    );
    said.matches("\"block_id\"").count()
}

/// The local branch's pointer and ref log, as bytes: "the branch did not move" is these two being equal.
pub(super) fn branch_bytes(repo: &Path) -> (Vec<u8>, Vec<u8>) {
    (
        std::fs::read(repo.join(POINTER)).unwrap(),
        std::fs::read(repo.join(LOG)).unwrap(),
    )
}

pub(super) fn has_received_pointer(repo: &Path) -> bool {
    text(
        &support::prikk(repo)
            .args(["branch", "list"])
            .output()
            .unwrap(),
    )
    .contains("remotes/heads/main")
}

#[test]
fn a_keyless_receiver_adopts_a_bundle_with_records_then_advances_the_branch() {
    // Perturbation: let `plan_adoption` fall through for an existing ref (the pre-0.70.0 rule): the second import lands under `remotes/`.
    let source = sender("r154p2-advance-sender", 2);
    let first = export_records(&source, "advance-1");
    let receiver = keyless_receiver("r154p2-advance-receiver");

    // The first import creates the branch, with no key of the receiver's: the sender's records publish it.
    let created = import(&receiver, &first, &["--adopt"]);
    support::ok(&created, "first import --adopt");
    let said = text(&created);
    assert!(
        said.contains("heads/main: adopted as a local branch"),
        "{said}"
    );
    assert!(
        said.contains("published with the sender's own ref-log records"),
        "{said}"
    );
    assert_eq!(blocks(&receiver), 2);
    support::ok(&verify(&receiver), "verify after the first import");

    // The sender grows by two states; the receiver already holds the branch.
    grow(&source, 2);
    grow(&source, 3);
    let second = export_records(&source, "advance-2");

    // The preview says one thing: where it lands. The received-pointer class line is not printed for a branch that would be advanced.
    let said = text(&preview(&receiver, &second, false));
    assert!(
        said.contains(
            "would land: heads/main (a local branch, advanced by 2 states, published with the sender's own records)"
        ),
        "{said}"
    );
    assert!(
        !said.contains("would classify as"),
        "an adopted landing prints no received-pointer class: {said}"
    );
    let json = text(&preview(&receiver, &second, true));
    assert!(json.contains("\"advanced_states\": 2"), "{json}");
    assert!(
        json.contains("\"published_with\": \"carried-records\""),
        "{json}"
    );
    assert_eq!(blocks(&receiver), 2, "a preview writes nothing");

    let advanced = import(&receiver, &second, &["--adopt", "--format", "json"]);
    support::ok(&advanced, "second import --adopt");
    let json = text(&advanced);
    assert!(json.contains("\"adopted\": true"), "{json}");
    assert!(json.contains("\"advanced_states\": 2"), "{json}");
    assert!(
        json.contains("\"published_with\": \"carried-records\""),
        "{json}"
    );
    assert!(json.contains("\"object_count\""), "{json}");
    assert_eq!(blocks(&receiver), 4);
    for (path, _) in FILES.iter().take(4) {
        assert!(receiver.join(path).exists(), "{path} is in the worktree");
    }
    support::ok(&verify(&receiver), "verify after the advance");
    assert!(
        !has_received_pointer(&receiver),
        "an adopted advance leaves no received pointer"
    );
}

#[test]
fn a_branch_that_already_holds_the_tip_has_nothing_to_adopt_and_gets_no_received_pointer() {
    // Perturbation: let the A3 case fall through (it then writes `remotes/heads/main`, which this test refuses).
    let source = sender("r154p2-tip-sender", 2);
    let bundle = export_records(&source, "tip");
    let receiver = keyless_receiver("r154p2-tip-receiver");
    support::ok(&import(&receiver, &bundle, &["--adopt"]), "adopt");
    let before = branch_bytes(&receiver);
    let again = import(&receiver, &bundle, &["--adopt"]);
    support::ok(&again, "the same import again");
    let said = text(&again);
    assert!(said.contains("nothing to adopt"), "{said}");
    assert!(!said.contains("adopted as a local branch"), "{said}");
    assert!(
        !said.contains("class:") && !said.contains("ref state chain:"),
        "nothing was received, so no class against a pointer: {said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
    assert!(!has_received_pointer(&receiver), "{said}");
    // 0.70.0 fix round, §2: the preview of the same delivery says what the import says, once. Perturbation: print the received-pointer class beside it (the
    // pre-fix output: *would classify as: no-local-history*, then *would land: heads/main (not adopted)*).
    let said = text(&preview(&receiver, &bundle, false));
    assert!(
        said.contains("bundle import --adopt of this delivery: heads/main: nothing to adopt"),
        "{said}"
    );
    assert!(
        !said.contains("would classify as")
            && !said.contains("  ref state chain:")
            && !said.contains("would land:"),
        "one answer, not two: {said}"
    );
    assert!(
        said.contains("already holds RefState"),
        "the reason is under it: {said}"
    );
    let json = text(&preview(&receiver, &bundle, true));
    assert!(json.contains("\"advanced_states\": 0"), "{json}");
    // The JSON keeps its fields.
    let json = text(&import(
        &receiver,
        &bundle,
        &["--adopt", "--format", "json"],
    ));
    assert!(json.contains("\"class\":"), "{json}");
}

#[test]
fn a_delivery_that_does_not_extend_the_branch_lands_as_received_and_moves_nothing() {
    // Perturbation: advance whatever is delivered (the `walk_chain` stop is dropped): each case below would publish.
    let source = sender("r154p2-shape-sender", 2);
    let older = export_records(&source, "shape-older");
    grow(&source, 2);
    let newer = export_records(&source, "shape-newer");
    let receiver = keyless_receiver("r154p2-shape-receiver");
    support::ok(&import(&receiver, &newer, &["--adopt"]), "adopt newer");
    let before = branch_bytes(&receiver);

    // A4: the local branch is ahead of the bundle.
    // Part 3 (review ruling 2): it does what A3 does. Nothing in it is new, so nothing is written, and no `remotes/` pointer says a state the
    // branch already holds is merely received.
    let behind = import(&receiver, &older, &["--adopt"]);
    support::ok(&behind, "older bundle");
    let said = text(&behind);
    assert!(said.contains("nothing to adopt"), "{said}");
    assert!(said.contains("which contains this bundle's tip"), "{said}");
    assert!(!said.contains("not adopted:"), "{said}");
    assert_eq!(branch_bytes(&receiver), before);
    assert!(!has_received_pointer(&receiver), "{said}");

    // A5: both advanced from the same state. The receiver is a copy of the sender at three states, and each grows by one of its own.
    let sibling = support::unique_repo("r154p2-shape-sibling");
    copy_tree(&source, &sibling);
    grow(&sibling, 3);
    grow(&source, 4);
    let theirs = export_records(&source, "shape-sibling");
    let sibling_before = branch_bytes(&sibling);
    let diverged = import(&sibling, &theirs, &["--adopt"]);
    support::ok(&diverged, "diverged");
    let said = text(&diverged);
    assert!(said.contains("both advanced from RefState"), "{said}");
    assert!(
        said.contains("no maintainer key of its own")
            && said.contains("in a new repository")
            && said.contains("`prikk bundle import --adopt` of this repository's")
            && !said.contains("Bring it in with"),
        "a forge cannot merge, so it names the other maintainer's new repository: {said}"
    );
    assert_eq!(branch_bytes(&sibling), sibling_before);

    // A7: nothing in common.
    let stranger = sender("r154p2-shape-stranger", 2);
    let unrelated = export_records(&stranger, "shape-unrelated");
    let alone = keyless_receiver("r154p2-shape-alone");
    support::ok(&import(&alone, &newer, &["--adopt"]), "adopt newer");
    let alone_before = branch_bytes(&alone);
    let apart = import(&alone, &unrelated, &["--adopt"]);
    support::ok(&apart, "unrelated");
    let said = text(&apart);
    assert!(said.contains("shares no RefState"), "{said}");
    assert_eq!(branch_bytes(&alone), alone_before);
}

#[test]
fn a_state_signed_by_a_key_not_adopted_here_lands_as_received_naming_the_key() {
    // Perturbation: skip `verify_trusted_publication_envelope` on the advance's states (B2): the branch then moves onto an unadopted key.
    // The third state is sealed by another key, and its record is written by `ref complete` under the **adopted** key, so only the
    // state's own check can refuse it: a record check alone would let it through.
    let source = sender("r154p2-b2-sender", 2);
    let first = export_records(&source, "b2-1");
    let other_seed = [0x61_u8; 32];
    sender_adopts(&source, "r154p2-other", &other_seed);
    let saved = PathBuf::from(format!("{}.log", source.display()));
    std::fs::copy(source.join(LOG), &saved).unwrap();
    std::fs::write(source.join("c.txt"), b"three\n").unwrap();
    support::ok(&support::commit(&source, "heads/main", "c"), "commit");
    support::ok(
        &support::prikk(&source)
            .env("PRIKK_MAINTAINER_KEY_ID", "r154p2-other")
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&other_seed)),
            )
            .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
            .output()
            .unwrap(),
        "seal by another key",
    );
    std::fs::copy(&saved, source.join(LOG)).unwrap();
    support::ok(
        &support::prikk(&source)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(["ref", "complete", "heads/main"])
            .output()
            .unwrap(),
        "ref complete by the adopted key",
    );
    let second = export_records(&source, "b2-2");
    let receiver = keyless_receiver("r154p2-b2-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let before = branch_bytes(&receiver);
    let refused = import(&receiver, &second, &["--adopt"]);
    support::ok(&refused, "second import lands as received");
    let said = text(&refused);
    assert!(said.contains("not adopted:"), "{said}");
    assert!(said.contains("is signed by r154p2-other"), "{said}");
    assert!(
        !said.contains("ref-log record for RefState"),
        "it is the state, not its record, that no adopted key vouches for: {said}"
    );
    assert!(said.contains("prikk trust maintainer add"), "{said}");
    assert_eq!(branch_bytes(&receiver), before);
    assert_eq!(blocks(&receiver), 2);
    assert!(has_received_pointer(&receiver), "the history is kept");
}

#[test]
fn unsealed_work_or_a_dirty_worktree_keeps_the_advance_as_received() {
    // Perturbation: publish before the obstacles are checked: the branch moves under the user's work.
    let source = sender("r154p2-c4-sender", 2);
    let first = export_records(&source, "c4-1");
    grow(&source, 2);
    let second = export_records(&source, "c4-2");
    let receiver = keyless_receiver("r154p2-c4-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let before = branch_bytes(&receiver);

    // A modified tracked file: the worktree is not clean.
    std::fs::write(receiver.join("a.txt"), b"edited\n").unwrap();
    let dirty = import(&receiver, &second, &["--adopt"]);
    let said = text(&dirty);
    assert_eq!(
        dirty.status.code(),
        Some(0),
        "a landing as received is a success: {said}"
    );
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("the history is kept as remotes/heads/main"),
        "{said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
    assert_eq!(
        std::fs::read(receiver.join("a.txt")).unwrap(),
        b"edited\n",
        "the user's edit is untouched"
    );
}

#[test]
fn a_record_signed_by_a_key_not_adopted_here_lands_as_received() {
    // Perturbation: skip the per-record predicate (B6): the advance is then published under a signer this repository has not adopted.
    // The sender's third state is signed by the adopted key, but its record is written by `ref complete` under another key: a real flow.
    let source = sender("r154p2-b6-sender", 2);
    let first = export_records(&source, "b6-1");
    // Seal a third state, then lose its record (the log goes back one record), and complete it as another key.
    sender_adopts(&source, "r154p2-record-key", &[0x71_u8; 32]);
    let saved = PathBuf::from(format!("{}.log", source.display()));
    std::fs::copy(source.join(LOG), &saved).unwrap();
    grow(&source, 2);
    std::fs::copy(&saved, source.join(LOG)).unwrap();
    let other_seed = [0x71_u8; 32];
    let completed = support::prikk(&source)
        .env("PRIKK_MAINTAINER_KEY_ID", "r154p2-record-key")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&other_seed)),
        )
        .args(["ref", "complete", "heads/main"])
        .output()
        .unwrap();
    support::ok(&completed, "ref complete by another key");
    let second = export_records(&source, "b6-2");
    let receiver = keyless_receiver("r154p2-b6-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let before = branch_bytes(&receiver);
    let refused = import(&receiver, &second, &["--adopt"]);
    support::ok(&refused, "lands as received");
    let said = text(&refused);
    assert!(said.contains("not adopted:"), "{said}");
    assert!(said.contains("ref-log record for RefState"), "{said}");
    assert!(said.contains("r154p2-record-key"), "{said}");
    assert!(said.contains("prikk trust maintainer add"), "{said}");
    assert_eq!(branch_bytes(&receiver), before);
}

#[test]
fn a_pointer_that_leads_the_log_by_one_is_finished_by_the_bundles_record_on_a_keyless_receiver() {
    // Perturbation: drop the `finish_first` write (Finding 1): the import then refuses, and the keyless receiver has no `ref complete`.
    let source = sender("r154p2-f1-sender", 2);
    let first = export_records(&source, "f1-1");
    grow(&source, 2);
    let second = export_records(&source, "f1-2");
    let receiver = keyless_receiver("r154p2-f1-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let log_one = PathBuf::from(format!("{}.log", receiver.display()));
    std::fs::copy(receiver.join(LOG), &log_one).unwrap();
    support::ok(&import(&receiver, &second, &["--adopt"]), "advance");
    // The pointer is at state 3, and the log is put back to hold two records: the pointer leads by exactly one.
    std::fs::copy(&log_one, receiver.join(LOG)).unwrap();
    let blocked = verify(&receiver);
    assert_ne!(blocked.status.code(), Some(0), "{}", text(&blocked));

    let finished = import(&receiver, &second, &["--adopt"]);
    let said = text(&finished);
    assert_eq!(finished.status.code(), Some(0), "{said}");
    assert!(
        said.contains("finished the interrupted publication"),
        "{said}"
    );
    support::ok(&verify(&receiver), "verify after the keyless finish");
}

#[test]
fn a_pointer_two_ahead_of_the_log_refuses_before_any_write_naming_a_way_out() {
    // Perturbation: only check `leads_by_one == true` for the log (drop the refusal): the advance then writes onto a disagreeing ref.
    let source = sender("r154p2-d7-sender", 2);
    let first = export_records(&source, "d7-1");
    grow(&source, 2);
    grow(&source, 3);
    let second = export_records(&source, "d7-2");
    let receiver = keyless_receiver("r154p2-d7-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let log_two = PathBuf::from(format!("{}.log", receiver.display()));
    std::fs::copy(receiver.join(LOG), &log_two).unwrap();
    support::ok(&import(&receiver, &second, &["--adopt"]), "advance");
    std::fs::copy(&log_two, receiver.join(LOG)).unwrap();
    let before = branch_bytes(&receiver);
    let refused = import(&receiver, &second, &["--adopt"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("pointer and ref log disagree"), "{said}");
    assert!(
        said.contains("run `prikk verify`") && !said.contains("ref complete"),
        "two states apart is not what `ref complete` finishes, so it is not named: {said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
}

#[test]
fn the_archive_import_of_an_existing_branch_still_lands_as_received_with_todays_sentence() {
    // Perturbation: wire `archive import --adopt` to the bundle's `advance_start` (no `require_ref_absent`): it would advance, which the archive does not.
    // 0.70.0 Series 4c-fix (3.1): a receiver at the archive's tip (or ahead of it) says *already here*; this one is **behind** it (a copy of the sender before its second generation), which is what
    // still lands as received.
    let source = sender("r154p2-archive-sender", 1);
    let receiver = support::unique_repo("r154p2-archive-receiver");
    copy_tree(&source, &receiver);
    support::generation(&source, "heads/main", "later.txt", b"later\n", "later");
    let archive =
        std::env::temp_dir().join(format!("r154p2-archive-{}.parc", support::unique_suffix()));
    let exported = support::prikk(&source)
        .args(["archive", "export"])
        .arg(&archive)
        .output()
        .unwrap();
    support::ok(&exported, "archive export");
    let before = branch_bytes(&receiver);
    let imported = support::prikk(&receiver)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["archive", "import"])
        .arg(&archive)
        .arg("--adopt")
        .output()
        .unwrap();
    let said = text(&imported);
    assert!(
        said.contains("a local branch heads/main already exists")
            && said.contains("adopting onto an existing ref is not done"),
        "{said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
}

#[test]
fn two_imports_of_the_same_advance_at_once_publish_it_once() {
    // Perturbation: take the container locks after the decision instead of before it: both read the same tip, and the second publishes
    // over the first (the log then holds the states twice, or the CAS refuses with a worse sentence).
    let source = sender("r154p2-race-sender", 2);
    let first = export_records(&source, "race-1");
    grow(&source, 2);
    grow(&source, 3);
    let second = export_records(&source, "race-2");
    let receiver = keyless_receiver("r154p2-race-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");

    let spawn = || {
        support::prikk(&receiver)
            .env("PRIKK_LOCK_WAIT_SECONDS", "30")
            .args(["bundle", "import", "--input"])
            .arg(&second)
            .arg("--adopt")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (a, b) = (spawn(), spawn());
    let (a, b) = (a.wait_with_output().unwrap(), b.wait_with_output().unwrap());
    let (said_a, said_b) = (text(&a), text(&b));
    assert_eq!(a.status.code(), Some(0), "{said_a}");
    assert_eq!(b.status.code(), Some(0), "{said_b}");
    let adoptions = [&said_a, &said_b]
        .iter()
        .filter(|said| said.contains("advanced by 2 states"))
        .count();
    let nothing = [&said_a, &said_b]
        .iter()
        .filter(|said| said.contains("nothing to adopt"))
        .count();
    assert_eq!((adoptions, nothing), (1, 1), "{said_a}\n---\n{said_b}");
    assert_eq!(blocks(&receiver), 4);
    support::ok(&verify(&receiver), "verify after two racing imports");
}

#[test]
fn a_branch_with_states_by_two_adopted_keys_verifies() {
    // Perturbation: publish a carried record under the receiver's own key instead of the sender's: verify reports a signer that is not the state's.
    let source = sender("r154p2-twokeys-sender", 2);
    let first = export_records(&source, "twokeys-1");
    let other_seed = [0x81_u8; 32];
    sender_adopts(&source, "r154p2-second", &other_seed);
    std::fs::write(source.join("c.txt"), b"three\n").unwrap();
    support::ok(&support::commit(&source, "heads/main", "c"), "commit");
    support::ok(
        &support::prikk(&source)
            .env("PRIKK_MAINTAINER_KEY_ID", "r154p2-second")
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&other_seed)),
            )
            .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
            .output()
            .unwrap(),
        "seal by the second key",
    );
    let second = export_records(&source, "twokeys-2");
    let receiver = keyless_receiver("r154p2-twokeys-receiver");
    // The receiver adopts both keys: the advance is then by an adopted key throughout.
    let signer =
        prikk_store::Ed25519MaintainerSigner::from_seed("r154p2-second", &other_seed).unwrap();
    support::ok(
        &support::prikk(&receiver)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "r154p2-second",
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "adopt the second key",
    );
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let advanced = import(&receiver, &second, &["--adopt"]);
    support::ok(&advanced, "advance");
    assert!(
        text(&advanced).contains("advanced by 1 state"),
        "{}",
        text(&advanced)
    );
    support::ok(&verify(&receiver), "verify with two adopted keys");
    assert_eq!(blocks(&receiver), 3);
}

//! RFC 154 §6, 0.70.0 Part 3, through the compiled binary: the own-key route for an existing branch (D3), the keyless forms of every way out
//! (Finding 2), the received pointer an adoption makes redundant (E1), and the current-branch and closed-branch rules (C3 to C7), each walked
//! to `verify` 0 where there is a way on.
//!
//! The helpers are Part 2's. Each test names the perturbation that turns it red (`red-controls.py`, Part 3).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::r154_part2_advance_by_carried_records::{
    LOG, blocks, branch_bytes, copy_tree, export_records, grow, has_received_pointer, import,
    keyless_receiver, preview, sender, sender_adopts, text, verify,
};
use crate::support;
use prikk_store::MaintainerSigner as _;
use std::path::{Path, PathBuf};
use std::process::Output;

const RECEIVER_KEY_ID: &str = "r154p3-receiver";
const RECEIVER_SEED: [u8; 32] = [0x52; 32];

/// `prikk` in `repo` as a receiver **with a maintainer key of its own**.
fn as_receiver(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", RECEIVER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&RECEIVER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

/// A receiver with its own key, **adopted** here, and the sender's key adopted.
fn keyed_receiver(tag: &str) -> PathBuf {
    let repo = keyless_receiver(tag);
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
        "adopt the receiver's own key",
    );
    repo
}

fn import_as(repo: &Path, bundle: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["bundle", "import", "--input", bundle.to_str().unwrap()];
    args.extend_from_slice(extra);
    as_receiver(repo, &args)
}

fn plain_export(repo: &Path, tag: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("r154p3-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(repo)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&out)
            .output()
            .unwrap(),
        "bundle export",
    );
    out
}

fn list(repo: &Path) -> String {
    text(
        &support::prikk(repo)
            .args(["branch", "list"])
            .output()
            .unwrap(),
    )
}

#[test]
fn a_bundle_without_records_advances_an_existing_branch_under_the_receivers_own_key() {
    // Perturbation (D3): let an existing branch fall through for a bundle with no records (Part 2's rule): the second import lands as received.
    let source = sender("r154p3-d3-sender", 2);
    let first = plain_export(&source, "d3-1");
    let receiver = keyed_receiver("r154p3-d3-receiver");
    let created = import_as(&receiver, &first, &["--adopt"]);
    support::ok(&created, "adopt the plain bundle");
    assert!(
        text(&created).contains("published by your own maintainer key"),
        "{}",
        text(&created)
    );
    grow(&source, 2);
    grow(&source, 3);
    let second = plain_export(&source, "d3-2");
    let advanced = import_as(&receiver, &second, &["--adopt", "--format", "json"]);
    support::ok(&advanced, "advance under the receiver's key");
    let json = text(&advanced);
    assert!(json.contains("\"adopted\": true"), "{json}");
    assert!(json.contains("\"advanced_states\": 2"), "{json}");
    assert!(json.contains("\"published_with\": \"own-key\""), "{json}");
    assert_eq!(blocks(&receiver), 4);
    for path in ["c.txt", "d.txt"] {
        assert!(receiver.join(path).exists(), "{path} is in the worktree");
    }
    support::ok(&verify(&receiver), "verify after the own-key advance");
    assert!(!has_received_pointer(&receiver));
}

#[test]
fn a_receiver_with_no_key_is_refused_for_a_bundle_without_records_and_nothing_is_written() {
    // Perturbation (D1): restore the old sentence ("publishes the branch under your own maintainer key, and none is usable"): it names no way
    // that a forge can take.
    let source = sender("r154p3-d1-sender", 2);
    let plain = plain_export(&source, "d1");
    let receiver = keyless_receiver("r154p3-d1-receiver");
    let before = store_files(&receiver);
    let refused = import(&receiver, &plain, &["--adopt"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("this bundle carries no ref-log records")
            && said.contains("no usable maintainer key of its own"),
        "{said}"
    );
    let flag = said
        .find("bundle export --with-ref-log")
        .expect("names the flag");
    // Round 4 review §3.1: `prikk setup` is refused in a repository that exists; the way that works is `key generate`.
    let setup = said
        .find(&prikk_store::new_key_command(
            prikk_store::NewKeyRole::Maintainer,
        ))
        .expect("names key generate");
    assert!(!said.contains("prikk setup"), "{said}");
    assert!(
        flag < setup,
        "the way meant for a forge comes first: {said}"
    );
    assert_eq!(store_files(&receiver), before);
    // The preview says the same.
    let previewed = preview(&receiver, &plain, false);
    assert_eq!(previewed.status.code(), Some(1), "{}", text(&previewed));
    assert!(text(&previewed).contains("no usable maintainer key of its own"));
    // And a bundle that carries records needs no key: the same receiver adopts it.
    let records = export_records(&source, "d1-records");
    support::ok(&import(&receiver, &records, &["--adopt"]), "records adopt");
}

/// Every file under `.prikk`, by path and bytes, but the lock files.
fn store_files(repo: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![repo.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains("lock"))
            {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

#[test]
fn a_configured_key_this_repository_has_not_adopted_gets_the_keyless_way_out() {
    // Perturbation: decide `has_own_key` from the configuration alone (drop the adopted check): the sentence names `prikk merge`, which refuses
    // a key this repository has not adopted.
    let source = sender("r154p3-standing-sender", 2);
    let sibling = support::unique_repo("r154p3-standing-sibling");
    // The receiver is a copy of the sender, so both advance from one state.
    copy_tree(&source, &sibling);
    grow(&sibling, 2);
    grow(&source, 3);
    let theirs = export_records(&source, "standing");
    // A seed is configured and its file exists; the key is **not** adopted here.
    let unadopted = support::prikk(&sibling)
        .env("PRIKK_MAINTAINER_KEY_ID", "r154p3-unadopted")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x93_u8; 32])),
        )
        .args(["bundle", "import", "--input"])
        .arg(&theirs)
        .arg("--adopt")
        .output()
        .unwrap();
    let said = text(&unadopted);
    assert!(said.contains("both advanced from RefState"), "{said}");
    assert!(
        said.contains("no maintainer key of its own") && !said.contains("Bring it in with"),
        "a configured key that is not adopted cannot sign here: {said}"
    );
    // The adopted key gets the command.
    let adopted = support::prikk(&sibling)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["bundle", "import", "--input"])
        .arg(&theirs)
        .arg("--adopt")
        .output()
        .unwrap();
    let said = text(&adopted);
    assert!(
        said.contains("Merge it here, where heads/main is the chain to keep: `prikk merge --allow-no-audit --into heads/main --from remotes/heads/main`"),
        "{said}"
    );
}

#[test]
fn an_adoption_removes_the_received_pointer_its_chain_contains_and_keeps_one_it_does_not() {
    // Perturbations (E1): never remove (the first half turns red); always remove (the second half turns red).
    let source = sender("r154p3-e1-sender", 2);
    let first = export_records(&source, "e1-1");
    let receiver = keyless_receiver("r154p3-e1-receiver");
    // A plain import leaves a received pointer for the bundle's state.
    support::ok(&import(&receiver, &first, &[]), "plain import");
    assert!(has_received_pointer(&receiver));
    let adopted = import(&receiver, &first, &["--adopt", "--format", "json"]);
    support::ok(&adopted, "adopt");
    let json = text(&adopted);
    assert!(
        json.contains("\"removed_received_pointer\": \""),
        "the pointer's state is named: {json}"
    );
    assert!(json.contains("\"kept_received_pointer\": null"), "{json}");
    assert!(
        !has_received_pointer(&receiver),
        "the branch now holds the pointer's state: {}",
        list(&receiver)
    );
    support::ok(&verify(&receiver), "verify after E1");

    // A pointer the adopted chain does not contain stays, and is named.
    let stranger = sender("r154p3-e1-stranger", 2);
    let theirs = export_records(&stranger, "e1-stranger");
    let other = keyless_receiver("r154p3-e1-other");
    support::ok(
        &import(&other, &theirs, &[]),
        "plain import of the other history",
    );
    let ours = export_records(&source, "e1-ours");
    let refused = import(&other, &ours, &["--adopt"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let forced = import(&other, &ours, &["--adopt", "--allow-non-fast-forward"]);
    support::ok(&forced, "adopt over a received pointer it does not contain");
    let said = text(&forced);
    assert!(
        said.contains("heads/main: adopted as a local branch"),
        "{said}"
    );
    assert!(
        said.contains("kept the received pointer remotes/heads/main"),
        "{said}"
    );
    assert!(has_received_pointer(&other), "{}", list(&other));
}

#[test]
fn unsealed_work_for_the_branch_keeps_the_advance_as_received() {
    // Perturbation: drop `require_queue_does_not_own` for an existing branch: the advance is published under the user's queued work.
    let source = sender("r154p3-queue-sender", 2);
    let first = export_records(&source, "queue-1");
    grow(&source, 2);
    let second = export_records(&source, "queue-2");
    let receiver = keyed_receiver("r154p3-queue-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    std::fs::write(receiver.join("mine.txt"), b"mine\n").unwrap();
    support::ok(
        &support::commit(&receiver, "heads/main", "mine"),
        "commit, unsealed",
    );
    let before = branch_bytes(&receiver);
    let kept = import(&receiver, &second, &["--adopt"]);
    let said = text(&kept);
    assert_eq!(kept.status.code(), Some(0), "{said}");
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("the active WAL holds unsealed work for heads/main"),
        "{said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
    // The way on: seal, then the delivery no longer extends (A5), and `merge` brings it in; `verify` 0.
    support::ok(
        &as_receiver(
            &receiver,
            &["seal", "--allow-no-audit", "--ref", "heads/main"],
        ),
        "seal",
    );
    let sealed = import_as(&receiver, &second, &["--adopt"]);
    assert!(
        text(&sealed).contains("both advanced from RefState"),
        "{}",
        text(&sealed)
    );
    support::ok(
        &as_receiver(
            &receiver,
            &[
                "merge",
                "--allow-no-audit",
                "--into",
                "heads/main",
                "--from",
                "remotes/heads/main",
            ],
        ),
        "merge",
    );
    support::ok(&verify(&receiver), "verify after the walk");
}

#[test]
fn a_closed_local_branch_lands_as_received_with_the_way_that_fits_the_key() {
    // Perturbation: drop the closed-branch check (C5): the advance is published onto a closed branch.
    let source = sender("r154p3-c5-sender", 2);
    let first = export_records(&source, "c5-1");
    grow(&source, 2);
    let second = export_records(&source, "c5-2");
    let receiver = keyed_receiver("r154p3-c5-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    support::ok(
        &as_receiver(&receiver, &["branch", "close", "heads/main"]),
        "close",
    );
    let before = branch_bytes(&receiver);
    // With a key: `branch reopen`, then the merge.
    let keyed = import_as(&receiver, &second, &["--adopt"]);
    let said = text(&keyed);
    assert!(said.contains("is closed here"), "{said}");
    assert!(said.contains("`prikk branch reopen heads/main`"), "{said}");
    assert_eq!(branch_bytes(&receiver), before);
    // With none: reopening signs, so the sentence says plainly that it cannot be done here.
    let keyless = import(&receiver, &second, &["--adopt"]);
    let said = text(&keyless);
    assert!(
        said.contains("is closed here")
            && said.contains("needs a maintainer key this repository does not have"),
        "{said}"
    );
    // The walk with a key: reopen. The delivery's tip block holds the block the branch is at (the reopening state names the same block), so since 0.71.0 (rule J) the branch takes it by
    // one state of its own, and `verify` is 0; before 0.71.0 the delivery "no longer extended" and `merge` was the way.
    support::ok(
        &as_receiver(&receiver, &["branch", "reopen", "heads/main"]),
        "reopen",
    );
    let after = import_as(&receiver, &second, &["--adopt"]);
    assert!(
        text(&after).contains("moved to block") && text(&after).contains("one new state"),
        "{}",
        text(&after)
    );
    support::ok(&verify(&receiver), "verify after reopening and the import");
}

/// The sender closes `heads/main`, the branch it works on.
fn close_on_sender(source: &Path) {
    support::trust_maintainer(source);
    support::ok(
        &support::prikk(source)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(["branch", "close", "heads/main"])
            .output()
            .unwrap(),
        "the sender closes heads/main",
    );
}

#[test]
fn an_advance_that_closes_a_branch_that_is_not_current_is_adopted_close_included() {
    // Perturbation (C6): refuse any advance that closes (drop the `is_current` condition): the close then lands as received.
    let source = sender("r154p3-c6-sender", 2);
    let first = export_records(&source, "c6-1");
    close_on_sender(&source);
    let second = export_records(&source, "c6-2");
    let receiver = keyed_receiver("r154p3-c6-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    support::ok(
        &as_receiver(
            &receiver,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "create heads/other",
    );
    support::ok(
        &as_receiver(&receiver, &["branch", "switch", "heads/other"]),
        "switch",
    );
    let closed = import_as(&receiver, &second, &["--adopt"]);
    support::ok(&closed, "adopt the close");
    let said = text(&closed);
    assert!(
        said.contains("heads/main: advanced by 1 state, published with the sender's records"),
        "{said}"
    );
    let all = text(
        &support::prikk(&receiver)
            .args(["branch", "list", "--all"])
            .output()
            .unwrap(),
    );
    assert!(
        all.contains("heads/main") && all.contains("(closed)"),
        "{all}"
    );
    support::ok(&verify(&receiver), "verify after adopting a close");
}

#[test]
fn an_advance_that_closes_the_current_branch_lands_as_received_naming_how_to_stop_it_being_current()
{
    // Perturbation (C7): drop the refusal: the repository is left on a closed current branch, which readers refuse.
    let source = sender("r154p3-c7-sender", 2);
    let first = export_records(&source, "c7-1");
    close_on_sender(&source);
    let second = export_records(&source, "c7-2");

    // (a) another branch exists: the sentence names `branch switch`, and the walk ends with the close adopted and `verify` 0.
    let receiver = keyed_receiver("r154p3-c7-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    support::ok(
        &as_receiver(
            &receiver,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "create heads/other",
    );
    let before = branch_bytes(&receiver);
    let refused = import_as(&receiver, &second, &["--adopt"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(0), "{said}");
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("which is the current branch here")
            && said.contains("`prikk branch switch heads/other`"),
        "{said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
    support::ok(
        &as_receiver(&receiver, &["branch", "switch", "heads/other"]),
        "switch",
    );
    let adopted = import_as(&receiver, &second, &["--adopt"]);
    assert!(
        text(&adopted)
            .contains("heads/main: advanced by 1 state, published with the sender's records"),
        "{}",
        text(&adopted)
    );
    support::ok(&verify(&receiver), "verify after the close is adopted");

    // (b) no other branch: the sentence says so and names creating one first, with the command.
    let alone = keyed_receiver("r154p3-c7-alone");
    support::ok(&import(&alone, &first, &["--adopt"]), "adopt first");
    let said = text(&import_as(&alone, &second, &["--adopt"]));
    assert!(
        said.contains("this repository has no other branch"),
        "{said}"
    );
    assert!(
        said.contains("`prikk branch create heads/<name> --from heads/main`")
            && said.contains("`prikk branch switch heads/<name>`"),
        "{said}"
    );
    support::ok(
        &as_receiver(
            &alone,
            &["branch", "create", "heads/work", "--from", "heads/main"],
        ),
        "create the branch it named",
    );
    support::ok(
        &as_receiver(&alone, &["branch", "switch", "heads/work"]),
        "switch",
    );
    let adopted = import_as(&alone, &second, &["--adopt"]);
    assert!(
        text(&adopted)
            .contains("heads/main: advanced by 1 state, published with the sender's records"),
        "{}",
        text(&adopted)
    );
    support::ok(&verify(&alone), "verify after the close is adopted");
}

#[test]
fn a_pointer_that_leads_the_log_by_one_names_ref_complete_to_a_key_holder_and_it_runs() {
    // Perturbation (D7, with a key): name nothing, or the keyless sentence: a key holder is not told the command that finishes it.
    let source = sender("r154p3-d7-sender", 2);
    let first = plain_export(&source, "d7-1");
    grow(&source, 2);
    let second = plain_export(&source, "d7-2");
    let receiver = keyed_receiver("r154p3-d7-receiver");
    support::ok(&import_as(&receiver, &first, &["--adopt"]), "adopt first");
    let log_one = PathBuf::from(format!("{}.log", receiver.display()));
    std::fs::copy(receiver.join(LOG), &log_one).unwrap();
    support::ok(&import_as(&receiver, &second, &["--adopt"]), "advance");
    // The pointer is at state 3 and the log holds two records: it leads by exactly one.
    std::fs::copy(&log_one, receiver.join(LOG)).unwrap();
    let before = branch_bytes(&receiver);
    let refused = import_as(&receiver, &second, &["--adopt"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("`prikk ref complete heads/main` finishes it"),
        "{said}"
    );
    assert_eq!(branch_bytes(&receiver), before);
    // The command it names runs, and then the same import is at its tip.
    support::ok(
        &as_receiver(&receiver, &["ref", "complete", "heads/main"]),
        "ref complete",
    );
    let again = import_as(&receiver, &second, &["--adopt"]);
    assert!(
        text(&again).contains("nothing to adopt"),
        "{}",
        text(&again)
    );
    support::ok(&verify(&receiver), "verify after the way out");
}

#[test]
fn an_advance_whose_blocks_this_repository_does_not_trust_publishes_nothing_and_writes_no_file() {
    // Perturbation: skip `judge_delivered` for an existing branch: the advance is published and its files written.
    // The new state is signed by the adopted key; the Block behind it is sealed by a key this repository has not adopted.
    let source = sender("r154p3-replay-sender", 2);
    let first = export_records(&source, "replay-1");
    let other_seed = [0x99_u8; 32];
    sender_adopts(&source, "r154p3-block-key", &other_seed);
    let fixed = |args: &[&str]| {
        support::prikk(&source)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(args)
            .output()
            .unwrap()
    };
    support::ok(
        &fixed(&["branch", "create", "heads/side", "--from", "heads/main"]),
        "create heads/side",
    );
    support::ok(
        &fixed(&["branch", "switch", "heads/side"]),
        "switch to heads/side",
    );
    std::fs::write(source.join("side.txt"), b"side\n").unwrap();
    support::ok(
        &support::commit(&source, "heads/side", "side"),
        "commit on heads/side",
    );
    support::ok(
        &support::prikk(&source)
            .env("PRIKK_MAINTAINER_KEY_ID", "r154p3-block-key")
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&other_seed)),
            )
            .args(["seal", "--allow-no-audit", "--ref", "heads/side"])
            .output()
            .unwrap(),
        "seal on heads/side by the other key",
    );
    support::ok(
        &fixed(&["branch", "switch", "heads/main"]),
        "back to heads/main",
    );
    support::ok(
        &fixed(&[
            "merge",
            "--allow-no-audit",
            "--into",
            "heads/main",
            "--from",
            "heads/side",
        ]),
        "merge heads/side into heads/main under the adopted key",
    );
    let second = export_records(&source, "replay-2");
    let receiver = keyless_receiver("r154p3-replay-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let before = branch_bytes(&receiver);
    let refused = import(&receiver, &second, &["--adopt"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(0), "{said}");
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("its history holds records this repository does not trust"),
        "{said}"
    );
    assert_eq!(branch_bytes(&receiver), before, "nothing was published");
    assert_eq!(blocks(&receiver), 2);
    assert!(
        !receiver.join("side.txt").exists(),
        "the worktree was not written"
    );
    support::ok(
        &verify(&receiver),
        "verify: the history is kept as received",
    );
}

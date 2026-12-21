//! RFC 154, 0.70.0 Part 4, through the compiled binary: the controls Part 3 left (a stale worktree record on a forge, B4's retirement sentences,
//! the keyless D7), the ways out run as a set to `verify` 0 with and without a key, and the interrupted and concurrent imports.
//!
//! Each test names the perturbation that turns it red (`red-controls.py`, Part 4).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::r154_part2_advance_by_carried_records::{
    LOG, branch_bytes, export_records, grow, import, keyless_receiver, sender, sender_adopts, text,
    verify,
};
use crate::support;

const RECEIVER_KEY_ID: &str = "r154p3f-receiver";
const RECEIVER_SEED: [u8; 32] = [0x53; 32];

#[test]
fn a_forge_with_a_stale_worktree_record_is_not_told_to_commit_or_seal_either() {
    // Perturbation: `for_the_key_holder_or_not` leaves the clause `merge`'s sentence adds for a stale record (§2.2 of the Part 3 fix review).
    let s = sender("r154p3f-stale-s", 2);
    let first = export_records(&s, "stale-1");
    grow(&s, 2);
    let second = export_records(&s, "stale-2");
    let forge = keyless_receiver("r154p3f-stale-forge");
    support::ok(&import(&forge, &first, &["--adopt"]), "adopt first");
    // The worktree was last written from another branch: a commit and a seal there leave the record naming it.
    support::ok(
        &support::branch_create(&forge, "heads/other", "heads/main"),
        "create heads/other",
    );
    std::fs::write(forge.join("o.txt"), b"other\n").unwrap();
    support::ok(
        &support::commit(&forge, "heads/other", "o"),
        "commit on heads/other",
    );
    support::ok(&support::seal(&forge, "heads/other"), "seal heads/other");
    std::fs::write(forge.join("a.txt"), b"edited\n").unwrap();
    let before = branch_bytes(&forge);

    let said = text(&import(&forge, &second, &["--adopt"]));
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("this worktree was last written from heads/other")
            || said.contains("this worktree's record is still of heads/other"),
        "the fixture reaches the stale-record sentence: {said}"
    );
    assert!(
        !said.contains("commit it")
            && !said.contains("prikk commit")
            && !said.contains("prikk seal"),
        "a repository that cannot sign is told neither to commit nor to seal: {said}"
    );
    assert!(said.contains("restore"), "{said}");
    assert_eq!(branch_bytes(&forge), before);
}

#[test]
fn a_state_signed_by_a_key_retired_before_it_says_so_and_moves_nothing() {
    // Perturbation (B4): `untrusted_reason` stops asking the policy for `after_retirement`: the sentence is the plain *has not adopted that key* one.
    let s = sender("r154p3f-b4-s", 2);
    let first = export_records(&s, "b4-1");
    grow(&s, 2);
    let second = export_records(&s, "b4-2");
    let r = keyless_receiver("r154p3f-b4-r");
    support::ok(&import(&r, &first, &["--adopt"]), "adopt first");
    // The receiver adopts another key (a repository must adopt somebody), then retires the sender's at the branch's tip: what the sender's key
    // signs after that point does not count.
    sender_adopts(&r, RECEIVER_KEY_ID, &RECEIVER_SEED);
    support::ok(
        &support::prikk(&r)
            .args([
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                support::MAINTAINER_KEY_ID,
            ])
            .output()
            .unwrap(),
        "retire the sender's key",
    );
    let before = branch_bytes(&r);
    let kept = import(&r, &second, &["--adopt"]);
    let said = text(&kept);
    assert_eq!(kept.status.code(), Some(0), "{said}");
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("retired") && said.contains("the point does not reach it"),
        "the sentence names the retirement, not a key that was never adopted: {said}"
    );
    assert!(!said.contains("has not adopted that key"), "{said}");
    assert_eq!(branch_bytes(&r), before);
    support::ok(&verify(&r), "verify");
}

#[test]
fn a_record_signed_by_a_key_retired_before_it_says_so_and_moves_nothing() {
    // Perturbation (B4, the record's sentence): `untrusted_record_reason` stops asking the policy for `after_retirement`.
    const RECORD_KEY: &str = "r154p3f-record-key";
    const RECORD_SEED: [u8; 32] = [0x72; 32];
    let source = sender("r154p3f-b4r-s", 2);
    let first = export_records(&source, "b4r-1");
    // A third state signed by the adopted key, its record lost and written again by `ref complete` under another key.
    sender_adopts(&source, RECORD_KEY, &RECORD_SEED);
    let saved = std::path::PathBuf::from(format!("{}.log", source.display()));
    std::fs::copy(source.join(LOG), &saved).unwrap();
    grow(&source, 2);
    std::fs::copy(&saved, source.join(LOG)).unwrap();
    let completed = support::prikk(&source)
        .env("PRIKK_MAINTAINER_KEY_ID", RECORD_KEY)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&RECORD_SEED)),
        )
        .args(["ref", "complete", "heads/main"])
        .output()
        .unwrap();
    support::ok(&completed, "ref complete under the other key");
    let second = export_records(&source, "b4r-2");

    let r = keyless_receiver("r154p3f-b4r-r");
    support::ok(&import(&r, &first, &["--adopt"]), "adopt first");
    // The receiver adopted that key, then retired it at the branch's tip: the record it wrote afterwards does not count.
    sender_adopts(&r, RECORD_KEY, &RECORD_SEED);
    support::ok(
        &support::prikk(&r)
            .args(["trust", "maintainer", "retire", "--key-id", RECORD_KEY])
            .output()
            .unwrap(),
        "retire the record's key",
    );
    let before = branch_bytes(&r);
    let kept = import(&r, &second, &["--adopt"]);
    let said = text(&kept);
    assert_eq!(kept.status.code(), Some(0), "{said}");
    assert!(said.contains("not adopted:"), "{said}");
    assert!(said.contains("ref-log record for RefState"), "{said}");
    assert!(
        said.contains("retired") && said.contains("the point does not reach it"),
        "{said}"
    );
    assert_eq!(branch_bytes(&r), before);
    support::ok(&verify(&r), "verify");
}

/// A copy of a `--with-ref-log` bundle **without the record of the state at `update_seq`** (the objects stay): what no 0.70.0 export can make,
/// because it refuses a log that lacks a record, so a hand-made bundle is the only way to meet the arm that answers one. The framing is
/// `encode_bundle`'s: magic, the ref name, the object count, one length-prefixed frame per object, the author keys, then the manifest, which
/// repeats the object count and ends with the scope tag.
fn without_the_record_of(bundle: &std::path::Path, update_seq: u64) -> std::path::PathBuf {
    fn be64(bytes: &[u8], at: usize) -> u64 {
        u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap())
    }
    let bytes = std::fs::read(bundle).unwrap();
    let mut at = 8;
    let name_len = be64(&bytes, at) as usize;
    at += 8 + name_len;
    let count_at = at;
    let count = be64(&bytes, at);
    at += 8;
    let mut out = bytes[..count_at].to_vec();
    out.extend_from_slice(&(count - 1).to_be_bytes());
    let mut dropped = false;
    for _ in 0..count {
        let len = be64(&bytes, at) as usize;
        let frame = &bytes[at + 8..at + 8 + len];
        let is_record = u16::from_be_bytes([frame[8], frame[9]]) == 0x04;
        let wanted = is_record && {
            let payload_len = be64(frame, 14) as usize;
            let payload = &frame[22..22 + payload_len];
            prikk_object::RefUpdatePayload::decode_canonical(payload)
                .unwrap()
                .update_seq
                == update_seq
        };
        if wanted {
            dropped = true;
        } else {
            out.extend_from_slice(&bytes[at..at + 8 + len]);
        }
        at += 8 + len;
    }
    assert!(dropped, "the bundle holds a record with that update_seq");
    // The author keys, then the manifest: its object count is the 16th byte-run from the end (count, then the scope tag).
    let tail = &bytes[at..];
    let manifest_count_at = tail.len() - 16;
    out.extend_from_slice(&tail[..manifest_count_at]);
    out.extend_from_slice(&(be64(tail, manifest_count_at) - 1).to_be_bytes());
    out.extend_from_slice(&tail[manifest_count_at + 8..]);
    let path = std::env::temp_dir().join(format!(
        "r154p4-no-record-{}.pbndl",
        support::unique_suffix()
    ));
    std::fs::write(&path, out).unwrap();
    path
}

#[test]
fn a_cut_publication_and_a_bundle_without_its_record_names_the_bundle_that_carries_it_on_a_keyless_receiver()
 {
    // Perturbation (D7, keyless): the keyless arm names `prikk ref complete` (which signs, and so cannot be run here), or names nothing.
    //
    // The delivery must extend the local tip (a sibling that diverges is A5 first) and carry no record for it. No export makes such a bundle,
    // so one is cut by hand from a sound one (`without_the_record_of`).
    let source = sender("r154p4-d7-sender", 2);
    let first = export_records(&source, "d7-1");
    grow(&source, 2);
    let second = export_records(&source, "d7-2");
    grow(&source, 3);
    let fourth = export_records(&source, "d7-4");

    let r = keyless_receiver("r154p4-d7-receiver");
    support::ok(&import(&r, &first, &["--adopt"]), "adopt first");
    let log_two = std::path::PathBuf::from(format!("{}.log", r.display()));
    std::fs::copy(r.join(LOG), &log_two).unwrap();
    support::ok(
        &import(&r, &second, &["--adopt"]),
        "advance to the third state",
    );
    // A publication that stopped after the pointer: the pointer is at state 3, the log holds two records.
    std::fs::copy(&log_two, r.join(LOG)).unwrap();
    let before = branch_bytes(&r);
    // The record the third state (update_seq 3: the first state is 1) would have carried.
    let skipping = without_the_record_of(&fourth, 3);

    let refused = import(&r, &skipping, &["--adopt"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "with a bundle made by `prikk bundle export --with-ref-log` that carries RefState"
        ),
        "{said}"
    );
    assert!(
        !said.contains("ref complete"),
        "a repository that cannot sign is not told a command that signs: {said}"
    );
    assert_eq!(branch_bytes(&r), before, "nothing was written");

    // The way it names: a bundle that carries the record finishes the publication, and the branch verifies.
    let finished = import(&r, &fourth, &["--adopt"]);
    support::ok(&finished, "the bundle that carries the record");
    support::ok(&verify(&r), "verify after the way out");
}

// ---- every way out, run to `verify` 0, with a key and without one ----

use std::path::{Path, PathBuf};
use std::process::Output;

fn as_key(repo: &Path, key_id: &str, seed: &[u8; 32], args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", key_id)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(seed)),
        )
        .args(args)
        .output()
        .unwrap()
}

/// A receiver whose adopted key is the sender's; with `keyed`, one more key (its own) is adopted, and `import_form` signs with it.
fn receiver_form(tag: &str, keyed: bool) -> PathBuf {
    let repo = keyless_receiver(tag);
    if keyed {
        sender_adopts(&repo, RECEIVER_KEY_ID, &RECEIVER_SEED);
    }
    repo
}

fn import_form(repo: &Path, bundle: &Path, keyed: bool, extra: &[&str]) -> Output {
    let mut args = vec!["bundle", "import", "--input", bundle.to_str().unwrap()];
    args.extend_from_slice(extra);
    if keyed {
        as_key(repo, RECEIVER_KEY_ID, &RECEIVER_SEED, &args)
    } else {
        support::prikk(repo).args(args).output().unwrap()
    }
}

fn assert_landed_as_received(output: &Output, expect: &[&str]) -> String {
    let said = text(output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("not adopted:"), "{said}");
    for part in expect {
        assert!(said.contains(part), "missing {part:?}: {said}");
    }
    said
}

fn assert_advanced(output: &Output) {
    let said = text(output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("heads/main: advanced by"), "{said}");
}

#[test]
fn the_key_ways_out_end_at_an_advanced_branch_that_verifies_with_a_key_and_without() {
    // Perturbation: a sentence names a key that is not the one the delivery needs (`untrusted_reason` names the receiver's own key), or the
    // adoption of the named key does not let the same import through.
    for keyed in [false, true] {
        let tag = if keyed { "keyed" } else { "keyless" };
        // B2: the state is signed by a key this repository has not adopted; the record is by the adopted key.
        let source = sender(&format!("r154p4-b2-{tag}"), 2);
        let first = export_records(&source, "wo-b2-1");
        let other_seed = [0x61_u8; 32];
        sender_adopts(&source, "r154p4-other", &other_seed);
        let saved = PathBuf::from(format!("{}.log", source.display()));
        std::fs::copy(source.join(LOG), &saved).unwrap();
        std::fs::write(source.join("c.txt"), b"three\n").unwrap();
        support::ok(&support::commit(&source, "heads/main", "c"), "commit");
        support::ok(
            &as_key(
                &source,
                "r154p4-other",
                &other_seed,
                &["seal", "--allow-no-audit", "--ref", "heads/main"],
            ),
            "seal by another key",
        );
        std::fs::copy(&saved, source.join(LOG)).unwrap();
        support::ok(
            &as_key(
                &source,
                support::MAINTAINER_KEY_ID,
                &support::MAINTAINER_SEED,
                &["ref", "complete", "heads/main"],
            ),
            "ref complete by the adopted key",
        );
        let second = export_records(&source, "wo-b2-2");
        let r = receiver_form(&format!("r154p4-b2r-{tag}"), keyed);
        support::ok(&import_form(&r, &first, keyed, &["--adopt"]), "adopt first");
        let before = branch_bytes(&r);
        assert_landed_as_received(
            &import_form(&r, &second, keyed, &["--adopt"]),
            &["is signed by r154p4-other", "prikk trust maintainer add"],
        );
        assert_eq!(branch_bytes(&r), before);
        // The way: adopt the key it names (it needs no key of this repository's own); the same import now advances the branch.
        sender_adopts(&r, "r154p4-other", &other_seed);
        assert_advanced(&import_form(&r, &second, keyed, &["--adopt"]));
        support::ok(&verify(&r), &format!("verify after the way out ({tag})"));
    }
}

#[test]
fn a_record_key_and_a_block_key_way_out_end_at_an_advanced_branch_that_verifies_with_a_key_and_without()
 {
    // Perturbation: the record's sentence names the state's key, or the replay refusal names no way (the replay arm is `judge_delivered`'s).
    for keyed in [false, true] {
        let tag = if keyed { "keyed" } else { "keyless" };
        // B6: the state is by the adopted key, its record by another.
        let record_seed = [0x71_u8; 32];
        let source = sender(&format!("r154p4-b6-{tag}"), 2);
        let first = export_records(&source, "wo-b6-1");
        sender_adopts(&source, "r154p4-record-key", &record_seed);
        let saved = PathBuf::from(format!("{}.log", source.display()));
        std::fs::copy(source.join(LOG), &saved).unwrap();
        grow(&source, 2);
        std::fs::copy(&saved, source.join(LOG)).unwrap();
        support::ok(
            &as_key(
                &source,
                "r154p4-record-key",
                &record_seed,
                &["ref", "complete", "heads/main"],
            ),
            "ref complete by another key",
        );
        let second = export_records(&source, "wo-b6-2");
        let r = receiver_form(&format!("r154p4-b6r-{tag}"), keyed);
        support::ok(&import_form(&r, &first, keyed, &["--adopt"]), "adopt first");
        assert_landed_as_received(
            &import_form(&r, &second, keyed, &["--adopt"]),
            &[
                "ref-log record for RefState",
                "r154p4-record-key",
                "prikk trust maintainer add",
            ],
        );
        sender_adopts(&r, "r154p4-record-key", &record_seed);
        assert_advanced(&import_form(&r, &second, keyed, &["--adopt"]));
        support::ok(&verify(&r), &format!("verify after B6 ({tag})"));

        // The replay: a Block sealed by a key this repository has not adopted, behind a state signed by the adopted one.
        let block_seed = [0x99_u8; 32];
        let source = sender(&format!("r154p4-replay-{tag}"), 2);
        let first = export_records(&source, "wo-rp-1");
        sender_adopts(&source, "r154p4-block-key", &block_seed);
        let fixed = |args: &[&str]| {
            as_key(
                &source,
                support::MAINTAINER_KEY_ID,
                &support::MAINTAINER_SEED,
                args,
            )
        };
        support::ok(
            &fixed(&["branch", "create", "heads/side", "--from", "heads/main"]),
            "create heads/side",
        );
        support::ok(&fixed(&["branch", "switch", "heads/side"]), "switch");
        std::fs::write(source.join("side.txt"), b"side\n").unwrap();
        support::ok(&support::commit(&source, "heads/side", "side"), "commit");
        support::ok(
            &as_key(
                &source,
                "r154p4-block-key",
                &block_seed,
                &["seal", "--allow-no-audit", "--ref", "heads/side"],
            ),
            "seal by the other key",
        );
        support::ok(&fixed(&["branch", "switch", "heads/main"]), "back");
        support::ok(
            &fixed(&[
                "merge",
                "--allow-no-audit",
                "--into",
                "heads/main",
                "--from",
                "heads/side",
            ]),
            "merge",
        );
        let second = export_records(&source, "wo-rp-2");
        let r = receiver_form(&format!("r154p4-rpr-{tag}"), keyed);
        support::ok(&import_form(&r, &first, keyed, &["--adopt"]), "adopt first");
        let said = assert_landed_as_received(
            &import_form(&r, &second, keyed, &["--adopt"]),
            &["does not trust"],
        );
        assert!(
            said.contains("Ways out:")
                && said.contains("prikk trust maintainer add --key-id <id> --public-key <hex>"),
            "{said}"
        );
        assert!(!r.join("side.txt").exists());
        sender_adopts(&r, "r154p4-block-key", &block_seed);
        assert_advanced(&import_form(&r, &second, keyed, &["--adopt"]));
        assert!(r.join("side.txt").exists(), "the worktree was written");
        support::ok(&verify(&r), &format!("verify after the replay way ({tag})"));
    }
}

#[test]
fn the_worktree_and_new_repository_ways_out_end_at_a_branch_that_verifies_with_a_key_and_without() {
    // Perturbation: C3 names no restore, or A7 names `prikk setup` to a repository that cannot sign (`init` makes the repository a forge can use).
    for keyed in [false, true] {
        let tag = if keyed { "keyed" } else { "keyless" };
        // C3: a dirty worktree. Restoring the file is the way; the same import then advances the branch.
        let source = sender(&format!("r154p4-c3-{tag}"), 2);
        let first = export_records(&source, "wo-c3-1");
        grow(&source, 2);
        let second = export_records(&source, "wo-c3-2");
        let r = receiver_form(&format!("r154p4-c3r-{tag}"), keyed);
        support::ok(&import_form(&r, &first, keyed, &["--adopt"]), "adopt first");
        std::fs::write(r.join("a.txt"), b"edited\n").unwrap();
        let before = branch_bytes(&r);
        let said = assert_landed_as_received(
            &import_form(&r, &second, keyed, &["--adopt"]),
            &["restore those files", "prikk worktree-status"],
        );
        assert_eq!(said.contains("commit it"), keyed, "{said}");
        assert_eq!(branch_bytes(&r), before);
        // `worktree-status` lists the file; putting it back as the branch holds it is the way.
        let listed = text(&support::prikk(&r).arg("worktree-status").output().unwrap());
        assert!(listed.contains("a.txt"), "{listed}");
        std::fs::write(r.join("a.txt"), b"one\n").unwrap();
        assert_advanced(&import_form(&r, &second, keyed, &["--adopt"]));
        support::ok(&verify(&r), &format!("verify after C3 ({tag})"));

        // A7: a history that shares no state with this branch lands as received; a new repository is the way, and it adopts it.
        let stranger = sender(&format!("r154p4-a7-s-{tag}"), 2);
        let theirs = export_records(&stranger, "wo-a7");
        let said = assert_landed_as_received(
            &import_form(&r, &theirs, keyed, &["--adopt"]),
            &["shares no RefState"],
        );
        assert!(
            said.contains(if keyed {
                "`prikk setup <new-dir>`"
            } else {
                "in a new, empty directory you have created, `prikk init`"
            }),
            "{said}"
        );
        support::run_new_repository_commands_as_named(&said, &format!("p5fix-a7-{tag}"));
        let fresh = receiver_form(&format!("r154p4-a7-new-{tag}"), keyed);
        let adopted = import_form(&fresh, &theirs, keyed, &["--adopt"]);
        support::ok(&adopted, "the new repository adopts it");
        assert!(text(&adopted).contains("heads/main: adopted as a local branch"));
        support::ok(&verify(&fresh), &format!("verify after A7 ({tag})"));
    }
}

#[test]
fn unsealed_work_and_a_closed_branch_on_a_forge_name_who_runs_what_and_the_walk_ends_at_the_next_sentence()
 {
    // Perturbation: the queue sentence for a forge names `prikk seal` as if it could run it here (`for_the_key_holder_or_not`).
    // Queue: the forge holds an author key (so it can commit) but no maintainer key (so it cannot seal).
    let source = sender("r154p4-q-s", 2);
    let first = export_records(&source, "q-1");
    grow(&source, 2);
    let second = export_records(&source, "q-2");
    let forge = keyless_receiver("r154p4-q-forge");
    support::ok(&import(&forge, &first, &["--adopt"]), "adopt first");
    std::fs::write(forge.join("mine.txt"), b"mine\n").unwrap();
    support::ok(
        &support::commit(&forge, "heads/main", "mine"),
        "commit, unsealed",
    );
    let before = branch_bytes(&forge);
    let said = assert_landed_as_received(
        &import(&forge, &second, &["--adopt"]),
        &["the active WAL holds unsealed work for heads/main"],
    );
    assert!(
        said.contains("whoever holds one runs `prikk seal --allow-no-audit --ref heads/main` here")
            && !said.contains("seal it ("),
        "a repository that cannot sign is told who seals, not to seal: {said}"
    );
    assert_eq!(branch_bytes(&forge), before);
    // Whoever holds a key seals it here; then the delivery no longer extends the branch (it has a state of its own), and the next sentence
    // is A5's, with its way out.
    support::ok(
        &as_key(
            &forge,
            support::MAINTAINER_KEY_ID,
            &support::MAINTAINER_SEED,
            &["seal", "--allow-no-audit", "--ref", "heads/main"],
        ),
        "the key holder seals it here",
    );
    let after = text(&import(&forge, &second, &["--adopt"]));
    assert!(after.contains("both advanced from RefState"), "{after}");
    assert!(after.contains("no maintainer key of its own"), "{after}");

    // With a key, the sentence is the plain one, and sealing is the way.
    let keyed = receiver_form("r154p4-q-keyed", true);
    support::ok(
        &import_form(&keyed, &first, true, &["--adopt"]),
        "adopt first",
    );
    std::fs::write(keyed.join("mine.txt"), b"mine\n").unwrap();
    support::ok(
        &support::commit(&keyed, "heads/main", "mine"),
        "commit, unsealed",
    );
    let said = assert_landed_as_received(
        &import_form(&keyed, &second, true, &["--adopt"]),
        &["seal it (`prikk seal --allow-no-audit --ref heads/main`)"],
    );
    assert!(!said.contains("whoever holds one"), "{said}");
}

#[test]
fn a_closed_branch_on_a_forge_names_who_reopens_it_and_the_walk_ends_at_a_sentence_that_fits() {
    // Perturbation: C5's keyless sentence names `prikk branch reopen` as if the forge could run it (`closed_sentence`).
    let source = sender("r154p4-c5-s", 2);
    let first = export_records(&source, "c5-1");
    grow(&source, 2);
    let second = export_records(&source, "c5-2");
    let forge = keyless_receiver("r154p4-c5-forge");
    support::ok(&import(&forge, &first, &["--adopt"]), "adopt first");
    // Someone with a key closes the branch here.
    support::ok(
        &as_key(
            &forge,
            support::MAINTAINER_KEY_ID,
            &support::MAINTAINER_SEED,
            &["branch", "close", "heads/main"],
        ),
        "close",
    );
    let before = branch_bytes(&forge);
    let said = assert_landed_as_received(
        &import(&forge, &second, &["--adopt"]),
        &[
            "heads/main is closed here",
            "whoever holds one runs `prikk branch reopen heads/main` here",
        ],
    );
    assert!(!said.contains("then bring the history in"), "{said}");
    assert_eq!(branch_bytes(&forge), before);
    // The key holder reopens it; the delivery no longer extends (reopening is a state of its own), and the sentence is A5's keyless one.
    support::ok(
        &as_key(
            &forge,
            support::MAINTAINER_KEY_ID,
            &support::MAINTAINER_SEED,
            &["branch", "reopen", "heads/main"],
        ),
        "reopen",
    );
    let after = text(&import(&forge, &second, &["--adopt"]));
    assert!(after.contains("both advanced from RefState"), "{after}");
    assert!(
        after.contains("no maintainer key of its own, so it cannot merge"),
        "{after}"
    );
    support::ok(&verify(&forge), "verify");
}

#[test]
fn two_sibling_advances_at_once_publish_exactly_one_and_the_other_lands_as_received() {
    // Perturbation: take the container locks after the decision instead of before it (RFC 154 §9): both read the same tip and both publish,
    // or the second is refused on the compare-and-swap with a worse sentence than *both advanced*.
    let source = sender("r154p4-sib-s", 2);
    let first = export_records(&source, "sib-1");
    let sibling_source = support::unique_repo("r154p4-sib-t");
    super::r154_part2_advance_by_carried_records::copy_tree(&source, &sibling_source);
    grow(&source, 2);
    grow(&sibling_source, 3);
    let one = export_records(&source, "sib-a");
    let two = export_records(&sibling_source, "sib-b");
    let receiver = keyless_receiver("r154p4-sib-r");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");

    let spawn = |bundle: &Path| {
        support::prikk(&receiver)
            .env("PRIKK_LOCK_WAIT_SECONDS", "30")
            .args(["bundle", "import", "--input"])
            .arg(bundle)
            .arg("--adopt")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (a, b) = (spawn(&one), spawn(&two));
    let (a, b) = (a.wait_with_output().unwrap(), b.wait_with_output().unwrap());
    let (said_a, said_b) = (text(&a), text(&b));
    assert_eq!(a.status.code(), Some(0), "{said_a}");
    assert_eq!(b.status.code(), Some(0), "{said_b}");
    let advanced = [&said_a, &said_b]
        .iter()
        .filter(|said| said.contains("heads/main: advanced by 1 state"))
        .count();
    let diverged = [&said_a, &said_b]
        .iter()
        .filter(|said| said.contains("both advanced from RefState"))
        .count();
    assert_eq!(
        (advanced, diverged),
        (1, 1),
        "exactly one publishes; the other is the sibling of what was published: {said_a}\n---\n{said_b}"
    );
    assert_eq!(
        super::r154_part2_advance_by_carried_records::blocks(&receiver),
        3
    );
    support::ok(&verify(&receiver), "verify after two racing siblings");
}

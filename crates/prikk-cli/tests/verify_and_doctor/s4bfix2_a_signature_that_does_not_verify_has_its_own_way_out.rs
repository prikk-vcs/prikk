//! 0.70.0 Series 4b-fix2 (§3.1 of the 4b-fix review): **a signature that does not verify has a way out of its own.** `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE` was given
//! the way out of *no trusted signature* (`prikk trust maintainer add …`), which cannot change it: the key is adopted already, or retired, and no trust command alters a signature.
//!
//! One repository, three ways, each run **as the sentence writes it, to `verify` exit 0**:
//!
//! | what reaches the forged block | the way | after it |
//! |---|---|---|
//! | only the received ref `remotes/heads/side` | `prikk received remove remotes/heads/side` | `verify` 0; **the forged object stays stored, so the honest archive of the same history imported there leaves `verify` at 1 again** (the sentence says the repository cannot take that history) |
//! | the same | a new repository: `prikk init`, this repository's `trust export` then `trust import`, a sound archive with `--adopt` | `verify` 0, the branch is local |
//! | a local branch | `.prikk/` put back from a copy taken before the delivery | `verify` 0 |
//!
//! `verify` and `doctor` say the same sentence; `verify --format json` names the way out `publication-signature-invalid` (`repair` `manual`: a person chooses the way).
//!
//! **Red control:** the old routing (the finding sent to `WayOut::PublicationTrust`) fails the first test and every other that reads the sentence.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::Write;
use std::path::PathBuf;

use crate::support;
use prikk_object::ObjectId;
use prikk_store::{
    Ed25519MaintainerSigner, RepositoryLayout, WayOut, export_archive, export_bundle_with_ref_log,
};

use super::j2b_received_unadopted::{
    add_received_block, adopted, publish_local_branch, repository_with_genesis, verify,
};

/// The key id the adopted key signs under, with another seed: what a forger sends.
fn forger() -> Ed25519MaintainerSigner {
    Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &[5u8; 32]).unwrap()
}

struct Affected {
    /// The repository the forged block arrived in (held only through `remotes/heads/side`).
    repo: PathBuf,
    /// A copy of the repository taken before the delivery.
    sound_copy: PathBuf,
    block: ObjectId,
    /// A sound archive and bundle of the same history: the block signed by the adopted key itself.
    honest_archive: PathBuf,
    honest_bundle: PathBuf,
}

fn affected(tag: &str) -> Affected {
    let (repo, genesis) = repository_with_genesis(&format!("{tag}-repo"));
    let sound_copy = support::unique_repo(&format!("{tag}-sound"));
    std::fs::remove_dir_all(&sound_copy).unwrap();
    support::copy_dir_recursive(&repo, &sound_copy);
    let block = add_received_block(&repo, genesis, &[&forger()]);

    // The sender's own repository: a copy of the repository before the delivery (so the same genesis), and the same block signed by the adopted key. An object's id does not
    // depend on its signatures.
    let source = support::unique_repo(&format!("{tag}-source"));
    std::fs::remove_dir_all(&source).unwrap();
    support::copy_dir_recursive(&sound_copy, &source);
    let honest_block = add_received_block(&source, genesis, &[&adopted()]);
    assert_eq!(
        honest_block, block,
        "the honest block has the forged block's id"
    );
    publish_local_branch(&source, block);
    // The bundle is of `heads/topic`, with the sender's ref-log records: a new repository has no key of its own to sign an advance with.
    let layout = RepositoryLayout::open(&source).unwrap();
    let honest_archive = source.join("honest.prepo");
    let mut bytes = Vec::new();
    export_archive(&layout, &mut bytes).expect("export archive");
    std::fs::File::create(&honest_archive)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    let honest_bundle = source.join("honest.pbndl");
    let (_report, bundle) =
        export_bundle_with_ref_log(&layout, "heads/topic").expect("export bundle");
    std::fs::write(&honest_bundle, bundle).unwrap();
    Affected {
        repo,
        sound_copy,
        block,
        honest_archive,
        honest_bundle,
    }
}

fn sentence() -> String {
    WayOut::PublicationSignatureInvalid.sentence()
}

fn said(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The way out `verify` and `doctor` print is the new one, the same sentence in both, and it is not the way out of a key that was not adopted. In JSON it is
/// `publication-signature-invalid`, `manual`. **Red control:** the finding routed to `WayOut::PublicationTrust` again.
#[test]
fn verify_and_doctor_name_the_ways_out_of_a_signature_that_does_not_verify() {
    let case = affected("s4bfix2-words");
    let run = verify(&case.repo);
    assert_eq!(run.code, 1, "{}", run.text);
    assert!(
        run.text.contains(&format!(
            "publication-trust [PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE]: block {}",
            case.block
        )),
        "{}",
        run.text
    );
    let sentence = sentence();
    let line = run
        .text
        .lines()
        .find(|line| line.starts_with("way out [a publication signature did not verify]"))
        .unwrap_or_else(|| panic!("no way-out line: {}", run.text));
    assert!(line.contains(&sentence), "{line}");
    for named in [
        "prikk received remove <ref>",
        "prikk trust export <file>",
        "prikk trust import <file>",
        "--adopt",
        "restore `.prikk/` from a sound copy",
        "this repository still cannot take that history",
    ] {
        assert!(sentence.contains(named), "{named}: {sentence}");
    }
    assert!(
        !line.contains("configure trusted MAINTAINER keys")
            && !line.contains("prikk trust maintainer add"),
        "a key is not the answer: {line}"
    );

    let doctor = support::prikk(&case.repo).arg("doctor").output().unwrap();
    assert!(said(&doctor).contains(&sentence), "{}", said(&doctor));
    // `doctor`'s own recommendation for the finding (not the `way out` line it prints from `verify`'s report): the typed document, the same sentence, `manual`.
    let doctor_json = support::prikk(&case.repo)
        .args(["doctor", "--format", "json"])
        .output()
        .unwrap();
    let document = support::json::parse(&String::from_utf8_lossy(&doctor_json.stdout));
    let issues = document.get("issues").as_array();
    let issue = issues
        .iter()
        .find(|issue| issue.get("code").as_str() == "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE")
        .unwrap_or_else(|| panic!("no such issue: {issues:?}"));
    assert_eq!(issue.get("recommendation").as_str(), sentence);
    assert_eq!(issue.get("repair").get("action").as_str(), "manual");

    let ways = run.json.get("ways_out").as_array();
    assert_eq!(ways.len(), 1, "{:?}", run.json.get("ways_out"));
    assert_eq!(
        ways[0].get("kind").as_str(),
        "publication-signature-invalid"
    );
    assert_eq!(ways[0].get("message").as_str(), sentence);
    assert_eq!(ways[0].get("repair").get("action").as_str(), "manual");
}

/// **The sentence's own commands for a new repository run as it writes them** (`prikk init` in a new, empty directory, and the sound-copy sequence's `prikk setup <new-dir>`).
#[test]
fn the_commands_that_make_a_new_repository_run_as_the_sentence_names_them() {
    let ran = support::run_new_repository_commands_as_named(&sentence(), "s4bfix2-new");
    assert!(ran.iter().any(|span| span == "prikk init"), "{ran:?}");
}

/// **Way 1.** `prikk received remove remotes/heads/side` ends the finding (`verify` 0), as the sentence says. **And the repository cannot take the real history afterwards:** the
/// forged object is stored under the id the honest one has, so the honest archive imported there leaves `verify` at 1 again, naming the same block. The sentence says so.
#[test]
fn way_one_removes_the_received_ref_and_the_repository_still_cannot_take_that_history() {
    let case = affected("s4bfix2-one");
    let removed = support::prikk(&case.repo)
        .args(["received", "remove", "remotes/heads/side"])
        .output()
        .unwrap();
    support::ok(&removed, "received remove");
    let after = verify(&case.repo);
    assert_eq!(after.code, 0, "{}", after.text);

    let imported = support::prikk(&case.repo)
        .args(["archive", "import", "--adopt"])
        .arg(&case.honest_archive)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "the honest archive is imported, not refused: {}",
        said(&imported)
    );
    let again = verify(&case.repo);
    assert_eq!(
        again.code, 1,
        "the forged object is stored under the honest one's id: {}",
        again.text
    );
    assert!(
        again.text.contains(&format!(
            "publication-trust [PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE]: block {}",
            case.block
        )),
        "{}",
        again.text
    );
    assert!(
        sentence().contains("this repository still cannot take that history"),
        "the first way says so"
    );
}

/// **Way 2.** A new repository (`prikk init` in a new, empty directory), this repository's trust record (`trust export`, then `trust import`), and a sound archive or bundle with
/// `--adopt`: `verify` 0 and the branch is local, for each of the two.
#[test]
fn way_two_a_new_repository_with_this_trust_record_takes_a_sound_archive_or_bundle() {
    let case = affected("s4bfix2-two");
    let record = case.repo.join("trust-record");
    let exported = support::prikk(&case.repo)
        .args(["trust", "export"])
        .arg(&record)
        .output()
        .unwrap();
    support::ok(&exported, "trust export");
    for (what, adopt) in [("archive", false), ("bundle", true)] {
        let fresh = support::unique_repo(&format!("s4bfix2-two-{what}"));
        support::init(&fresh);
        let imported = support::prikk(&fresh)
            .args(["trust", "import"])
            .arg(&record)
            .output()
            .unwrap();
        support::ok(&imported, "trust import");
        let output = if adopt {
            support::prikk(&fresh)
                .args(["bundle", "import", "--adopt", "--input"])
                .arg(&case.honest_bundle)
                .output()
                .unwrap()
        } else {
            support::prikk(&fresh)
                .args(["archive", "import", "--adopt"])
                .arg(&case.honest_archive)
                .output()
                .unwrap()
        };
        assert!(output.status.success(), "{what}: {}", said(&output));
        let checked = verify(&fresh);
        assert_eq!(checked.code, 0, "{what}: {}", checked.text);
        let branches = support::prikk(&fresh)
            .args(["branch", "list"])
            .output()
            .unwrap();
        assert!(
            said(&branches).contains("heads/topic") || said(&branches).contains("heads/main"),
            "{what}: the history is a local branch: {}",
            said(&branches)
        );
    }
}

/// **Way 3.** Where a local branch reaches the block: `.prikk/` put back from a copy taken before the delivery. `verify` is 1 with the branch (the same sentence), 0 after.
#[test]
fn way_three_a_local_branch_reaches_it_and_a_sound_copy_of_prikk_ends_it() {
    let case = affected("s4bfix2-three");
    publish_local_branch(&case.repo, case.block);
    let run = verify(&case.repo);
    assert_eq!(run.code, 1, "{}", run.text);
    assert!(run.text.contains(&sentence()), "{}", run.text);

    std::fs::remove_dir_all(case.repo.join(".prikk")).unwrap();
    support::copy_dir_recursive(&case.sound_copy.join(".prikk"), &case.repo.join(".prikk"));
    let restored = verify(&case.repo);
    assert_eq!(restored.code, 0, "{}", restored.text);
}

/// The key a finding names is called what it is: an adopted key in `verify`'s finding. (A retired key's is `by retired key`, in the import refusals of
/// `s4b_fix_a_delivered_point_is_walked_with_the_delivery.rs`.) **Red control:** `key_kind` answering `retired` for every key.
#[test]
fn the_finding_names_the_key_as_adopted() {
    let case = affected("s4bfix2-kind");
    let run = verify(&case.repo);
    assert!(
        run.text.contains(&format!(
            "block {} carries a MAINTAINER signature by adopted key {} that does not verify",
            case.block,
            support::MAINTAINER_KEY_ID
        )),
        "{}",
        run.text
    );
}

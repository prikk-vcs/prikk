//! 0.71.0 Series 1b, item 2: **a stored record that carries no maintainer signature has a way out that works.** `verify`'s way out said *adopt the key that signed it*, and nobody signed it:
//! no key exists to adopt, and `prikk trust maintainer add` cannot change that. (0.70.0 stops one at the door: `bundle import` and `archive import` refuse it before the first write. A
//! repository one of an older prikk's imports made holds one, and a test of a published release's own file is not repeatable here, so the record is written into the store as `j2b` does.)
//!
//! One repository, run **as the sentence writes it, to `verify` exit 0**, for each place such a record can stand:
//!
//! | what reaches the record | the way | after it |
//! |---|---|---|
//! | only the received ref `remotes/heads/side` | `prikk received remove remotes/heads/side` | `verify` 0; a sound import of the same history afterwards leaves `verify` at 0 |
//! | a local branch | `.prikk/` put back from a copy taken before the delivery | `verify` 0 |
//!
//! (The third way, a new repository, is the one `s4bfix2_…` runs for a signature that does not verify; the sentence is the same there.) `verify` and `doctor` say the same sentence; the
//! way out is `publication-unsigned` in JSON (`repair` `manual`).
//!
//! **Red control:** route the finding to `WayOut::PublicationKeyNotAdopted` again (the old words): every test that reads the sentence goes red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::PathBuf;

use crate::support;
use prikk_object::ObjectId;
use prikk_store::WayOut;

use super::j2b_received_unadopted::{
    add_received_block, adopted, publish_local_branch, repository_with_genesis, verify,
};

struct Affected {
    repo: PathBuf,
    sound_copy: PathBuf,
    block: ObjectId,
}

fn affected(tag: &str, local_branch: bool) -> Affected {
    let (repo, genesis) = repository_with_genesis(&format!("{tag}-repo"));
    let sound_copy = support::unique_repo(&format!("{tag}-sound"));
    std::fs::remove_dir_all(&sound_copy).unwrap();
    support::copy_dir_recursive(&repo, &sound_copy);
    let block = add_received_block(&repo, genesis, &[]);
    if local_branch {
        publish_local_branch(&repo, block);
    }
    Affected {
        repo,
        sound_copy,
        block,
    }
}

fn said(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `verify` and `doctor` name the way out of a record nobody signed, the same sentence in both; it does not tell anyone to adopt a key. **Red control:** the old routing.
#[test]
fn verify_and_doctor_do_not_say_adopt_the_key_that_signed_it_of_a_record_nobody_signed() {
    for local_branch in [false, true] {
        let case = affected("s1b-words", local_branch);
        let run = verify(&case.repo);
        assert_eq!(run.code, 1, "{}", run.text);
        assert!(
            run.text.contains(&format!(
                "publication-trust [PRIKK-TRUST-PUBLICATION-UNTRUSTED]: block {} has no trusted MAINTAINER signature",
                case.block
            )),
            "{}",
            run.text
        );
        let sentence = WayOut::PublicationUnsigned.sentence();
        let line = run
            .text
            .lines()
            .find(|line| {
                line.starts_with("way out [a stored record carries no maintainer signature]")
            })
            .unwrap_or_else(|| panic!("no way-out line: {}", run.text));
        assert!(line.contains(&sentence), "{line}");
        for named in [
            "nobody signed this record",
            "prikk received remove <ref>",
            "prikk trust export <file>",
            "restore `.prikk/` from a sound copy",
        ] {
            assert!(sentence.contains(named), "{named}: {sentence}");
        }
        assert!(
            !line.contains("adopt the key that signed it") && !line.contains("configure trusted"),
            "no key signed it: {line}"
        );
        assert!(
            !run.text
                .contains("way out [a publication's signing key is not adopted]"),
            "{}",
            run.text
        );

        let doctor = support::prikk(&case.repo).arg("doctor").output().unwrap();
        assert!(said(&doctor).contains(&sentence), "{}", said(&doctor));
        let ways = run.json.get("ways_out").as_array();
        assert_eq!(ways.len(), 1, "{:?}", run.json.get("ways_out"));
        assert_eq!(ways[0].get("kind").as_str(), "publication-unsigned");
        assert_eq!(ways[0].get("message").as_str(), sentence);
        assert_eq!(ways[0].get("repair").get("action").as_str(), "manual");
    }
}

/// **A key that is not adopted keeps its own sentence:** a received block signed by a stranger is information (`received-unadopted`) and its note still names the key; the unsigned case
/// did not change it.
#[test]
fn a_record_signed_by_a_key_not_adopted_still_says_adopt_that_key() {
    let (repo, genesis) = repository_with_genesis("s1b-stranger");
    let stranger =
        prikk_store::Ed25519MaintainerSigner::from_seed("stranger-key", &[9u8; 32]).unwrap();
    let block = add_received_block(&repo, genesis, &[&stranger]);
    publish_local_branch(&repo, block);
    let run = verify(&repo);
    assert_eq!(run.code, 1, "{}", run.text);
    let line = run
        .text
        .lines()
        .find(|line| line.starts_with("way out [a publication's signing key is not adopted]"))
        .unwrap_or_else(|| panic!("{}", run.text));
    assert_eq!(
        line.trim_start_matches("way out [a publication's signing key is not adopted]: "),
        WayOut::PublicationKeyNotAdopted.sentence()
    );
}

/// **Way 1** (only a received ref reaches it): `prikk received remove remotes/heads/side` ends the finding. **And a sound import of the same history afterwards is fine**, because the
/// record's latest stored version is the one judged: the sentence says so, and this runs it.
#[test]
fn way_one_removes_the_received_ref_and_a_sound_import_afterwards_is_judged_by_the_signed_record() {
    let case = affected("s1b-one", false);
    assert_eq!(verify(&case.repo).code, 1);
    let removed = support::prikk(&case.repo)
        .args(["received", "remove", "remotes/heads/side"])
        .output()
        .unwrap();
    support::ok(&removed, "received remove");
    let after = verify(&case.repo);
    assert_eq!(after.code, 0, "{}", after.text);
    // The honest history: the sender holds the same block, signed by the adopted key.
    let source = support::unique_repo("s1b-one-source");
    std::fs::remove_dir_all(&source).unwrap();
    support::copy_dir_recursive(&case.sound_copy, &source);
    let genesis = {
        let run = support::prikk(&source)
            .args(["log", "--format", "json"])
            .output()
            .unwrap();
        support::json::parse(&String::from_utf8_lossy(&run.stdout))
            .get("blocks")
            .as_array()[0]
            .get("block_id")
            .as_str()
            .parse::<ObjectId>()
            .unwrap()
    };
    let honest = add_received_block(&source, genesis, &[&adopted()]);
    assert_eq!(honest, case.block);
    publish_local_branch(&source, honest);
    let layout = prikk_store::RepositoryLayout::open(&source).unwrap();
    let (_report, bundle) =
        prikk_store::export_bundle_with_ref_log(&layout, "heads/topic").expect("export bundle");
    let file = source.join("honest.pbndl");
    std::fs::write(&file, bundle).unwrap();
    let imported = support::prikk(&case.repo)
        .args(["bundle", "import", "--adopt", "--input"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(imported.status.success(), "{}", said(&imported));
    let again = verify(&case.repo);
    assert_eq!(again.code, 0, "{}", again.text);
}

/// **Way 3** (a local branch reaches it): `.prikk/` put back from a copy taken before the delivery. Nothing in place repairs it: `branch close` succeeds, and `verify` is still 1.
#[test]
fn a_local_branch_is_answered_by_the_sound_copy_and_closing_it_does_not_answer_it() {
    let case = affected("s1b-three", true);
    assert_eq!(verify(&case.repo).code, 1);
    let closed = support::prikk(&case.repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["branch", "close", "heads/topic"])
        .output()
        .unwrap();
    support::ok(&closed, "branch close");
    let after = verify(&case.repo);
    assert_eq!(
        after.code, 1,
        "closing the branch is not a way out of a record nobody signed (it stays a finding): {}",
        after.text
    );
    let restored = support::unique_repo("s1b-three-restored");
    std::fs::remove_dir_all(&restored).unwrap();
    support::copy_dir_recursive(&case.sound_copy, &restored);
    assert_eq!(verify(&restored).code, 0);
}

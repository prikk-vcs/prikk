//! 0.61.0 Series 2 part 3, through the compiled binary: format 9 (the trust chain).
//!
//! * **`init` makes format 9, `format upgrade` moves 6, 7 or 8 to it and writes the marker only** (no chain, no container; the chain begins with the first trust change
//!   after it).
//! * **In a format-9 repository `trust maintainer add` and `remove` record a chain record and print what they printed**: the same arguments, exit codes and output as in
//!   format 8, and **they never read a seed**. In format 6, 7 and 8 they write exactly what they wrote, and no container appears.
//! * **A format-9 repository's bundles and archives declare format 8** and import into a format-8 receiver; **no artifact adopts anything**: importing one from a
//!   repository with a chain leaves the importer's adopted set and its trust containers byte for byte as they were.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-2/red-control-part3-*.log`): the verbs write the snapshot as well as the record; the bundle or archive declares 9
//! again; `format upgrade` creates the container; a verb that reads a seed.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::u4_artifact_format::{import_archive, import_bundle, receiver, store_bytes, temp_file};

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn marker(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".prikk/FORMAT")).unwrap()
}

fn chain_container(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn add(repo: &Path, key_id: &str, public_key: &str) -> Output {
    support::prikk(repo)
        .args([
            "trust",
            "maintainer",
            "add",
            "--key-id",
            key_id,
            "--public-key",
            public_key,
        ])
        .output()
        .unwrap()
}

fn remove(repo: &Path, key_id: &str) -> Output {
    support::prikk(repo)
        .args(["trust", "maintainer", "remove", "--key-id", key_id])
        .output()
        .unwrap()
}

fn list(repo: &Path) -> String {
    text(
        &support::prikk(repo)
            .args(["trust", "maintainer", "list"])
            .output()
            .unwrap(),
    )
}

/// What a command printed, said once: the exit code, standard output and standard error.
fn said(output: &Output) -> (Option<i32>, String, String) {
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

/// **Today's arguments, exit codes and output.** The same sequence of `add` and `remove` runs in a format-8 repository and in a format-9 one prints the same words
/// and exits the same way at every step: a new key, the same key again, a different key under a bound id, a removal, a repeated removal, a removal of an unknown id,
/// the removal of the last key, a re-adoption of a removed id with its key. The difference is only where it is written: format 8 appends a snapshot, format 9 a record.
#[test]
fn add_and_remove_say_in_format_9_what_they_say_in_format_8() {
    say_the_same(9);
}

/// The same in format 10 (0.63.0): the anchor changes nothing a verb says.
#[test]
fn add_and_remove_say_in_format_10_what_they_say_in_format_8() {
    say_the_same(10);
}

fn say_the_same(newer: u8) {
    let old = support::unique_repo(&format!("s2p3-say-8-for-{newer}"));
    support::init_at_format(&old, 8);
    let new = support::unique_repo(&format!("s2p3-say-{newer}"));
    if newer == 10 {
        support::init(&new);
    } else {
        support::init_at_format(&new, newer);
    }
    assert_eq!(marker(&new), format!("{newer}\n").into_bytes());
    type Step = Box<dyn Fn(&Path) -> Output>;
    let steps: Vec<Step> = vec![
        Box::new(|r| add(r, "first", &key_hex(1))),
        Box::new(|r| add(r, "first", &key_hex(1))),
        Box::new(|r| add(r, "second", &key_hex(2))),
        Box::new(|r| add(r, "second", &key_hex(3))),
        Box::new(|r| add(r, "SECOND", &key_hex(3))),
        Box::new(|r| remove(r, "second")),
        Box::new(|r| remove(r, "second")),
        Box::new(|r| add(r, "second", &key_hex(3))),
        Box::new(|r| add(r, "second", &key_hex(2))),
        Box::new(|r| remove(r, "nobody")),
        Box::new(|r| remove(r, "second")),
        Box::new(|r| remove(r, "first")),
        Box::new(|r| add(r, "ed25519-0123456789abcdef", &key_hex(5))),
        Box::new(|r| add(r, "zero", &"00".repeat(32))),
    ];
    for (index, step) in steps.iter().enumerate() {
        let (a, b) = (step(&old), step(&new));
        assert_eq!(
            said(&a),
            said(&b),
            "step {index}: format 8 and format {newer} differ"
        );
    }
    // The only difference is where the change went.
    assert!(!chain_container(&old).exists(), "format 8 writes no chain");
    assert!(
        std::fs::metadata(chain_container(&new)).unwrap().len() > 0,
        "format 9 recorded the changes"
    );
    // And the two repositories hold the same adopted keys (the list of format 9 also shows the chain, part 4; compare the keys).
    let keys_of = |repo: &Path| -> Vec<String> {
        list(repo)
            .lines()
            .filter(|line| line.starts_with("key id: ") || line.starts_with("maintainer "))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(keys_of(&old), keys_of(&new));
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_dir_all(&new);
}

/// **In format 9 the verbs write the chain and leave the policy and key containers alone** once the root epoch exists, and a one-step verb **never reads a seed**:
/// pointing the seed variables at nothing changes nothing about it.
#[test]
fn the_verbs_write_a_chain_record_and_never_read_a_seed() {
    let repo = support::unique_repo("s2p3-no-seed");
    support::init(&repo);
    // The root epoch, as `support::seal` leaves it: the first adoption.
    let output = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "does-not-exist")
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_AUTHOR_KEY_ID", "does-not-exist")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args([
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "one",
            "--public-key",
            &key_hex(1),
        ])
        .output()
        .unwrap();
    support::ok(&output, "add with no seed to be found");
    let before = store_bytes(&repo);
    for output in [
        support::prikk(&repo)
            .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "two",
                "--public-key",
                &key_hex(2),
            ])
            .output()
            .unwrap(),
        support::prikk(&repo)
            .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
            .args(["trust", "maintainer", "remove", "--key-id", "two"])
            .output()
            .unwrap(),
    ] {
        support::ok(&output, "a one-step verb");
    }
    let after = store_bytes(&repo);
    for name in [
        "keys.container",
        "policy-a.container",
        "policy-b.container",
        "policy-generation.log",
    ] {
        let path = repo.join(".prikk/trust").join(name);
        assert_eq!(
            before.get(&path),
            after.get(&path),
            "{name} is untouched once a chain exists"
        );
    }
    assert!(after[&chain_container(&repo)].len() > before[&chain_container(&repo)].len());
    let _ = std::fs::remove_dir_all(&repo);
}

/// `format upgrade` from 6, 7 and 8 writes the marker, the witness and the anchor (both empty: there is no chain): every other file is byte for byte as it was, no chain
/// container exists afterwards, and the chain begins with the first trust change after it.
#[test]
fn format_upgrade_writes_the_marker_and_an_empty_anchor_and_the_chain_begins_after_it() {
    for from in [6u8, 7, 8] {
        let repo = support::unique_repo(&format!("s2p3-upgrade-{from}"));
        support::init_at_format(&repo, from);
        support::generation(&repo, "heads/main", "a.txt", b"hello\n", "g");
        let before = store_bytes(&repo);
        let upgraded = support::prikk(&repo)
            .args(["format", "upgrade"])
            .output()
            .unwrap();
        support::ok(&upgraded, "format upgrade");
        assert!(
            text(&upgraded).contains(&format!("repository format: upgraded from {from} to 10")),
            "{}",
            text(&upgraded)
        );
        assert!(text(&upgraded).contains("prikk 0.62.0 and earlier refuse a format-10 repository"));
        let after = store_bytes(&repo);
        let mut expected = before;
        let marker_path = repo.join(".prikk/FORMAT");
        expected.insert(marker_path.clone(), b"10\n".to_vec());
        // 0.63.0: and the witness and the anchor a format-10 repository holds from the start, both empty (no chain yet).
        expected.insert(repo.join(".prikk/trust/witness.container"), Vec::new());
        expected.insert(repo.join(".prikk/anchor/trust.container"), Vec::new());
        assert!(
            after
                .iter()
                .filter(|(path, _)| !path.to_string_lossy().contains("cache"))
                .eq(expected
                    .iter()
                    .filter(|(path, _)| !path.to_string_lossy().contains("cache"))),
            "from {from}: nothing but the marker, the witness and the anchor changed"
        );
        assert!(
            !chain_container(&repo).exists(),
            "from {from}: the upgrade creates no chain"
        );
        support::ok(
            &support::prikk(&repo).arg("verify").output().unwrap(),
            "verify at 10",
        );
        // The first change after it is the first record; the adopted set carries on from the root epoch.
        let adopted_before = list(&repo);
        support::ok(&add(&repo, "later", &key_hex(7)), "add after the upgrade");
        assert!(chain_container(&repo).exists());
        let adopted_after = list(&repo);
        assert!(adopted_after.contains("later"), "{adopted_after}");
        assert!(
            adopted_before.contains(support::MAINTAINER_KEY_ID),
            "{adopted_before}"
        );
        assert!(
            adopted_after.contains(support::MAINTAINER_KEY_ID),
            "{adopted_after}"
        );
        support::ok(
            &support::prikk(&repo).arg("verify").output().unwrap(),
            "verify with a chain",
        );
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// In format 6, 7 and 8 the verbs write what they always wrote: a snapshot, and no chain container.
#[test]
fn older_formats_write_snapshots() {
    for format in [6u8, 7, 8] {
        let repo = support::unique_repo(&format!("s2p3-older-{format}"));
        support::init_at_format(&repo, format);
        support::ok(&add(&repo, "first", &key_hex(1)), "add");
        let policy_before = std::fs::read(repo.join(".prikk/trust/policy-a.container")).unwrap();
        support::ok(&add(&repo, "second", &key_hex(2)), "add");
        support::ok(&remove(&repo, "first"), "remove");
        let policy_after = std::fs::read(repo.join(".prikk/trust/policy-a.container")).unwrap();
        assert!(
            policy_after.len() > policy_before.len(),
            "format {format}: a snapshot per change"
        );
        assert!(
            !chain_container(&repo).exists(),
            "format {format}: no chain"
        );
        let _ = std::fs::remove_dir_all(&repo);
    }
}

fn export_artifacts(source: &Path, tag: &str) -> (PathBuf, PathBuf, String, String) {
    let bundle = temp_file(tag, "pbndl");
    let exported = support::prikk(source)
        .args(["bundle", "export", "--ref", "heads/main", "--output"])
        .arg(&bundle)
        .output()
        .unwrap();
    support::ok(&exported, "bundle export");
    let bundle_said = text(&exported);
    let archive = temp_file(tag, "parc");
    let exported = support::prikk(source)
        .args(["archive", "export"])
        .arg(&archive)
        .output()
        .unwrap();
    support::ok(&exported, "archive export");
    (bundle, archive, bundle_said, text(&exported))
}

/// **A format-9 repository's bundle and archive declare format 8**, say so, verify, and import into a format-8 receiver (and a format-9 one). The source here has a
/// chain: an adoption after its first seal.
#[test]
fn a_format_9_repositorys_artifacts_declare_8_and_import_into_a_format_8_receiver() {
    artifacts_declare_8(9);
}

/// The same from a format-10 source (0.63.0): its artifacts still declare 8, and the anchor travels in none of them.
#[test]
fn a_format_10_repositorys_artifacts_declare_8_and_import_into_a_format_8_receiver() {
    artifacts_declare_8(10);
}

fn artifacts_declare_8(format: u8) {
    let source = support::unique_repo(&format!("s2p3-artifacts-{format}"));
    if format == 10 {
        support::init(&source);
    } else {
        support::init_at_format(&source, format);
    }
    support::generation(&source, "heads/main", "a.txt", b"hello\n", "genesis");
    support::ok(&add(&source, "extra", &key_hex(9)), "a transition");
    assert!(chain_container(&source).exists());
    assert_eq!(marker(&source), format!("{format}\n").into_bytes());
    let (bundle, archive, bundle_said, _) = export_artifacts(&source, "s2p3");
    assert!(
        bundle_said.contains("repository format: 8"),
        "the bundle declares 8, not the repository's {format}: {bundle_said}"
    );
    for receiver_format in [8u8, 9, 10] {
        let repo = receiver("s2p3-receiver-bundle", receiver_format);
        support::ok(
            &import_bundle(&repo, &bundle),
            &format!("bundle import into format {receiver_format}"),
        );
        let _ = std::fs::remove_dir_all(&repo);
        let repo = receiver("s2p3-receiver-archive", receiver_format);
        support::ok(
            &import_archive(&repo, &archive),
            &format!("archive import into format {receiver_format}"),
        );
        let _ = std::fs::remove_dir_all(&repo);
    }
    // The manifests: the bundle's declared number, and the archive's, read back by `verify`.
    let nowhere = support::unique_repo("s2p3-verify-nowhere");
    for (what, args, file) in [
        (
            "bundle",
            vec!["bundle", "verify", "--format", "json", "--input"],
            &bundle,
        ),
        (
            "archive",
            vec!["archive", "verify", "--format", "json"],
            &archive,
        ),
    ] {
        let output = support::prikk(&nowhere)
            .args(&args)
            .arg(file)
            .output()
            .unwrap();
        support::ok(&output, &format!("{what} verify"));
        let said = text(&output);
        assert!(
            said.contains("\"repository_format\": 8"),
            "{what} declares format 8: {said}"
        );
        assert!(
            !said.contains(&format!("\"repository_format\": {format}")),
            "{said}"
        );
    }
    let _ = std::fs::remove_dir_all(&source);
}

/// **No artifact adopts anything** (RFC 172 §8 item 2): a receiver with a chain of its own imports a bundle and an archive from a repository that has a different
/// chain, and its adopted set and its trust containers (the root epoch's and the chain) are byte for byte what they were.
#[test]
fn importing_an_artifact_adopts_nothing_and_leaves_the_trust_tip_alone() {
    let source = support::unique_repo("s2p3-adopt-source");
    support::init(&source);
    support::generation(&source, "heads/main", "a.txt", b"hello\n", "genesis");
    support::ok(
        &add(&source, "from-the-source", &key_hex(11)),
        "a transition at the source",
    );
    support::ok(&remove(&source, "from-the-source"), "and its removal");
    support::ok(
        &add(&source, "only-the-source-trusts-me", &key_hex(12)),
        "another",
    );
    let (bundle, archive, _, _) = export_artifacts(&source, "s2p3-adopt");

    let receiver_repo = support::unique_repo("s2p3-adopt-receiver");
    support::init(&receiver_repo);
    support::ok(
        &add(&receiver_repo, "mine", &key_hex(21)),
        "the receiver's own transition",
    );
    let trust_bytes = |repo: &Path| -> Vec<(PathBuf, Vec<u8>)> {
        store_bytes(repo)
            .into_iter()
            // The maintainer trust: the key material, the policy and its generation log, and the chain. (`author-keys.container` is the author key index an import
            // may record into, which is not an adoption.)
            .filter(|(path, _)| {
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                path.components().any(|part| part.as_os_str() == "trust")
                    && name != "author-keys.container"
            })
            .collect()
    };
    let before = (trust_bytes(&receiver_repo), list(&receiver_repo));
    assert!(before.1.contains("mine"), "{}", before.1);
    support::ok(&import_bundle(&receiver_repo, &bundle), "bundle import");
    let after_bundle = (trust_bytes(&receiver_repo), list(&receiver_repo));
    assert!(before == after_bundle, "a bundle adopts nothing");
    support::ok(&import_archive(&receiver_repo, &archive), "archive import");
    let after_archive = (trust_bytes(&receiver_repo), list(&receiver_repo));
    assert!(before == after_archive, "an archive adopts nothing");
    assert!(!after_archive.1.contains("only-the-source-trusts-me"));
    let _ = std::fs::remove_dir_all(&source);
    let _ = std::fs::remove_dir_all(&receiver_repo);
}

/// **An archive carries the set a chain derives** (not the stale root epoch): `archive verify` of an archive from a repository whose keys changed by transition names
/// the carried keys as the repository has them, and the importing side reads the same.
#[test]
fn an_archive_from_a_chain_carries_the_derived_set() {
    let source = support::unique_repo("s2p3-carried");
    support::init(&source);
    support::generation(&source, "heads/main", "a.txt", b"hello\n", "genesis");
    support::ok(
        &add(&source, "added-by-transition", &key_hex(31)),
        "a transition",
    );
    let archive = temp_file("s2p3-carried", "parc");
    support::ok(
        &support::prikk(&source)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let nowhere = support::unique_repo("s2p3-carried-verify");
    let output = support::prikk(&nowhere)
        .args(["archive", "verify"])
        .arg(&archive)
        .output()
        .unwrap();
    support::ok(&output, "archive verify");
    let said = text(&output);
    assert!(
        said.contains("added-by-transition"),
        "the carried key is the derived set's: {said}"
    );
    assert!(said.contains(support::MAINTAINER_KEY_ID), "{said}");
    let _ = std::fs::remove_dir_all(&source);
}

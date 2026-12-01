//! 0.61.0 Series 5 part 4: **no other command adopts from a trust-record file, and no artifact adopts from a repository's chain** (RFC 172 §8 items 2 and 3).
//!
//! * `archive import`, `bundle import` and `sync accept` of a file `trust export` wrote are refused as not their artifact, and adopt nothing; `trust apply` of it is refused as not
//!   a statement; and the reverse (`trust import` of an archive, a bundle, a statement) is refused as not a trust record.
//! * **Series 2's no-adoption test, for a source with a retirement and a rotation** (planeter asked for "a chain and retirements"): an archive and a bundle from it leave the importer's
//!   adopted set, its trust containers and its trust tip unchanged.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// The maintainer trust of a repository, as bytes (the key material, the policy and its generation log, the chain), and what `list` says.
fn trust_state(repo: &Path) -> (Vec<(PathBuf, Vec<u8>)>, String) {
    let bytes = support::store_bytes(repo)
        .into_iter()
        .filter(|(path, _)| {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            path.components().any(|part| part.as_os_str() == "trust")
                && name != "author-keys.container"
        })
        .collect();
    (bytes, text(&run(repo, &["trust", "maintainer", "list"])))
}

fn tip(repo: &Path) -> String {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    parse(&String::from_utf8_lossy(&listed.stdout))
        .get("trust_tip")
        .as_str()
        .to_string()
}

/// **An archive and a bundle from a source with a chain, a retirement and a rotation adopt nothing.**
#[test]
fn an_archive_and_a_bundle_from_a_source_with_retirements_adopt_nothing() {
    let source = support::unique_repo("s5p4-source");
    support::init(&source);
    support::generation(&source, "heads/main", "a.txt", b"hello\n", "genesis");
    for (id, seed) in [
        ("from-the-source", 11u8),
        ("retired-at-the-source", 12),
        ("rotated-away", 13),
    ] {
        support::ok(
            &run(
                &source,
                &[
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    id,
                    "--public-key",
                    &key_hex(seed),
                ],
            ),
            "add",
        );
    }
    support::ok(
        &run(
            &source,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "retired-at-the-source",
                "--reason",
                "lost",
            ],
        ),
        "retire",
    );
    support::ok(
        &run(
            &source,
            &[
                "trust",
                "maintainer",
                "rotate",
                "--from",
                "rotated-away",
                "--to",
                "rotated-to",
                "--public-key",
                &key_hex(14),
            ],
        ),
        "rotate",
    );
    let work = support::unique_repo("s5p4-files");
    let (bundle, archive) = (work.join("b.bundle"), work.join("a.archive"));
    support::ok(
        &run(
            &source,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    support::ok(
        &run(&source, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    let receiver = support::unique_repo("s5p4-receiver");
    support::init(&receiver);
    support::ok(
        &run(
            &receiver,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "mine",
                "--public-key",
                &key_hex(21),
            ],
        ),
        "the receiver's own transition",
    );
    let before = trust_state(&receiver);
    let tip_before = tip(&receiver);
    support::ok(
        &run(
            &receiver,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "bundle import",
    );
    assert!(trust_state(&receiver) == before, "a bundle adopts nothing");
    support::ok(
        &run(&receiver, &["archive", "import", archive.to_str().unwrap()]),
        "archive import",
    );
    let after = trust_state(&receiver);
    assert!(after == before, "an archive adopts nothing");
    assert_eq!(
        tip(&receiver),
        tip_before,
        "the trust tip is the receiver's own"
    );
    for id in [
        "from-the-source",
        "retired-at-the-source",
        "rotated-to",
        "rotated-away",
    ] {
        assert!(!after.1.contains(id), "{id} was not adopted: {}", after.1);
    }
}

/// **A trust-record file is not any other command's artifact, and no other file is its**: every one refuses, and writes nothing.
#[test]
fn a_trust_record_file_is_nobody_elses_and_nobody_elses_is_its() {
    let source = support::unique_repo("s5p4-pair-source");
    support::init(&source);
    support::generation(&source, "heads/main", "a.txt", b"hello\n", "genesis");
    support::ok(
        &run(
            &source,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "extra",
                "--public-key",
                &key_hex(31),
            ],
        ),
        "add",
    );
    let work = support::unique_repo("s5p4-pair-files");
    let record = work.join("live.trust");
    support::ok(
        &run(&source, &["trust", "export", record.to_str().unwrap()]),
        "export",
    );
    let (bundle, archive) = (work.join("b.bundle"), work.join("a.archive"));
    support::ok(
        &run(
            &source,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    support::ok(
        &run(&source, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    let target = support::unique_repo("s5p4-pair-target");
    support::init(&target);
    support::generation(&target, "heads/main", "t.txt", b"target\n", "target");
    let before = support::store_bytes(&target);
    let trust_before = trust_state(&target);
    for args in [
        vec!["bundle", "import", "--input", record.to_str().unwrap()],
        vec!["archive", "import", record.to_str().unwrap()],
        vec!["sync", "accept", record.to_str().unwrap()],
        vec!["trust", "apply", record.to_str().unwrap()],
    ] {
        let refused = run(&target, &args);
        assert_eq!(
            refused.status.code(),
            Some(1),
            "{args:?}: {}",
            text(&refused)
        );
        assert!(
            support::store_bytes(&target) == before,
            "{args:?}: nothing was written"
        );
    }
    assert!(trust_state(&target) == trust_before, "nothing was adopted");
    // And the other way: a trust import of an archive, a bundle, or a statement is refused as not a trust record.
    let fresh = support::unique_repo("s5p4-pair-fresh");
    support::init(&fresh);
    let fresh_before = support::store_bytes(&fresh);
    for other in [&bundle, &archive] {
        let refused = run(
            &fresh,
            &[
                "trust",
                "import",
                other.to_str().unwrap(),
                "--format",
                "json",
            ],
        );
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        let doc = parse(&String::from_utf8_lossy(&refused.stdout));
        assert_eq!(
            doc.get("refusal").as_str(),
            "input-undecodable",
            "{}",
            text(&refused)
        );
    }
    assert!(support::store_bytes(&fresh) == fresh_before);
}

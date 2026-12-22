//! 0.70.0 Series 4b-fix: **a retirement's point is walked over the delivery and the repository together** (architect review of 4b, §3.2).
//!
//! A key K retired at a point that names blocks the receiver does not hold yet is judged **before** those blocks are stored: the walk of the point (`trust::retired`, once per policy) ended at
//! every block the store lacked and reached only the point's own tips, so K's signature on every older block counted for nothing. Two consequences, one test group each:
//!
//! 1. **A bundle with the sender's records** (`bundle export --with-ref-log`) into a keyless repository that has imported the trust record: the first `bundle import --adopt` landed
//!    `remotes/heads/main` and said the point *does not reach* a block it does reach; the second run adopted. `bundle preview --adopt` said the same. (The archive route was 4b's.)
//! 2. **A forged signature under a retired key's id** on a block the point reaches was **not refused before the first write**: the pre-write gate's walk reached nothing, so the signature was
//!    "not counted" and the object was admitted as one signed by an unknown key.
//!
//! The fix: a judgement of delivered objects walks the point over the delivery and the repository (`DeliveredAndStore`), each delivered object checked against its id (`IdChecked`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use prikk_store::MaintainerSigner as _;

use super::s4b_a_restore_adopts_on_the_first_run::{
    Backup, K_ID, K_SEED, has_local_branch, restoring, source, text,
};
use super::step3f_forged_publication_signature::{
    build_source_with_two_generations, export_archive_to, export_bundle_to,
};

const FORGER_SEED: [u8; 32] = [0xcd; 32];

fn bundle_of(repo: &Path, tag: &str) -> PathBuf {
    let bundle =
        std::env::temp_dir().join(format!("s4bfix-{tag}-{}.pbndl", support::unique_suffix()));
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
            .arg(&bundle)
            .output()
            .unwrap(),
        "bundle export --with-ref-log",
    );
    bundle
}

fn bundle_import(repo: &Path, bundle: &Path) -> Output {
    support::prikk(repo)
        .args(["bundle", "import", "--adopt", "--input"])
        .arg(bundle)
        .output()
        .unwrap()
}

fn bundle_preview_json(repo: &Path, bundle: &Path) -> String {
    let out = support::prikk(repo)
        .args([
            "bundle", "preview", "--adopt", "--format", "json", "--input",
        ])
        .arg(bundle)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// **The architect's case, `import` and `preview`.** K retired at the tips of the sender; the receiver is keyless and has imported the trust record. The point reaches every block of the bundle.
/// `preview --adopt` says it would adopt, the first `import --adopt` adopts, with `verify` 0, and prints **no** sentence about what *a plain import* keeps (the bundle was imported with `--adopt`).
/// Perturb: `plan_adoption` judges without the walk over the delivery (the `trusted` closure calls `verify_trusted_publication_envelope` alone): red.
#[test]
fn a_bundle_with_records_adopts_on_the_first_run_and_so_does_its_preview() {
    let backup = source("s4bfix-bundle-reached-source", false);
    let bundle = bundle_of(&backup.source_repo, "reached");
    let repo = restoring("s4bfix-bundle-reached", &backup, false);

    let preview = bundle_preview_json(&repo, &bundle);
    assert!(
        preview.contains("\"import_adoption\": {\"adopted\": true"),
        "preview says it would adopt: {preview}"
    );
    assert!(
        !has_local_branch(&repo),
        "a preview writes nothing: no branch"
    );

    let first = bundle_import(&repo, &bundle);
    let said = text(&first);
    assert_eq!(first.status.code(), Some(0), "{said}");
    assert!(
        said.contains("heads/main: adopted as a local branch"),
        "the first run adopts: {said}"
    );
    assert!(
        !said.contains("does not reach"),
        "no sentence that a reached block is not reached: {said}"
    );
    assert!(
        !said.contains("a plain import keeps"),
        "a bundle imported with --adopt is not described as a plain import: {said}"
    );
    assert!(has_local_branch(&repo), "heads/main is a local branch");
    assert_eq!(support::verify(&repo).status.code(), Some(0));

    // The same bundle again: the branch already holds its tip, nothing is adopted, and the records line does not call this *a plain import* (4b-fix 3.3).
    let again = text(&bundle_import(&repo, &bundle));
    assert!(
        again.contains("nothing to adopt")
            && again.contains("ref-log records: ")
            && again.contains(" carried, none stored"),
        "{again}"
    );
    assert!(
        !again.contains("a plain import keeps"),
        "--adopt was given, so this was not a plain import: {again}"
    );
}

/// **A point the bundle's blocks do not reach** (K's point moved to k1, so k2 is past it): `preview` and `import` both still refuse to adopt, with the retirement's sentence; nothing is adopted;
/// `verify` is 0. Perturb: the walk made over everything the delivery holds regardless of the point (a point that reaches all of it): red, k2 would be adopted.
#[test]
fn a_bundle_past_the_retirement_point_still_refuses_to_adopt_and_says_it_was_retired() {
    let backup = source("s4bfix-bundle-past-source", true);
    let bundle = bundle_of(&backup.source_repo, "past");
    let repo = restoring("s4bfix-bundle-past", &backup, true);

    let preview = bundle_preview_json(&repo, &bundle);
    assert!(
        preview.contains("\"import_adoption\": {\"adopted\": false")
            && preview.contains("retired")
            && preview.contains("the point does not reach it"),
        "preview refuses and says it was retired: {preview}"
    );
    for run in ["first", "second"] {
        let out = bundle_import(&repo, &bundle);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{run}: {said}");
        assert!(
            said.contains("received remotes/heads/main") && !said.contains("adopted as a local"),
            "{run}: not adopted: {said}"
        );
        assert!(
            said.contains("retired") && said.contains("the point does not reach it"),
            "{run}: the sentence names the retirement and the point: {said}"
        );
        assert!(
            !has_local_branch(&repo),
            "{run}: nothing adopted past the point"
        );
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{run}");
    }
}

/// An honest sibling of the forged history below: the same blocks (their ids do not depend on a signature), every one signed by K, K adopted next to the fixed maintainer and then retired at the
/// tips. Its trust record is what the receiver imports, so K's point names the blocks the forged archive carries.
fn honest_sibling(tag: &str) -> Backup {
    let layout =
        build_source_with_two_generations(&format!("{tag}-honest"), K_ID, &K_SEED, &K_SEED);
    let repo = layout.root().to_path_buf();
    let signer = prikk_store::Ed25519MaintainerSigner::from_seed(K_ID, &K_SEED).unwrap();
    support::trust_maintainer(&repo);
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                K_ID,
                "--public-key",
            ])
            .arg(support::hex(&signer.public_key_bytes()))
            .output()
            .unwrap(),
        "adopt K",
    );
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "maintainer", "retire", "--key-id", K_ID])
            .output()
            .unwrap(),
        "retire K at the tips",
    );
    let trust_record =
        std::env::temp_dir().join(format!("s4bfix-{tag}-{}.trust", support::unique_suffix()));
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "export"])
            .arg(&trust_record)
            .output()
            .unwrap(),
        "trust export",
    );
    let archive = std::env::temp_dir().join(format!(
        "s4bfix-{tag}-honest-{}.prepo",
        support::unique_suffix()
    ));
    export_archive_to(&layout, &archive);
    Backup {
        trust_record,
        archive,
        source_repo: repo,
    }
}

/// The history whose **older block carries a signature under K's id made with another seed** (a forgery, or another maintainer using the same id), the newer one K's own.
fn forged_ancestor(tag: &str) -> (PathBuf, PathBuf) {
    let layout =
        build_source_with_two_generations(&format!("{tag}-forged"), K_ID, &FORGER_SEED, &K_SEED);
    let archive = std::env::temp_dir().join(format!(
        "s4bfix-{tag}-forged-{}.prepo",
        support::unique_suffix()
    ));
    let bundle = std::env::temp_dir().join(format!(
        "s4bfix-{tag}-forged-{}.pbndl",
        support::unique_suffix()
    ));
    export_archive_to(&layout, &archive);
    export_bundle_to(&layout, &bundle);
    (archive, bundle)
}

fn archive_import(repo: &Path, archive: &Path, adopt: bool) -> Output {
    let mut command = support::prikk(repo);
    command.args(["archive", "import"]).arg(archive);
    if adopt {
        command.arg("--adopt");
    }
    command.output().unwrap()
}

/// **Control: the honest history is accepted.** The same shape signed only by K, K retired at its tips: both routes import it, so the refusals below are the signature's and not the fixture's.
#[test]
fn control_an_honest_history_under_a_retired_key_is_imported() {
    let honest = honest_sibling("s4bfix-ctl");
    let repo = restoring("s4bfix-ctl-dest", &honest, false);
    let out = archive_import(&repo, &honest.archive, false);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}

/// **A forged signature under a retired key's id, on a block the point reaches, is refused before the first write, as an active key's is** (archive, with and without `--adopt`): exit 1, the
/// `forged-publication-signature` refusal, the repository byte for byte as it was. Perturb: the archive's pre-write gate walks over the repository alone (`DeliveredAndStore` removed from
/// `refuse_forged_publication_signatures_before_admission`): red.
#[test]
fn an_archive_with_a_forged_signature_under_a_retired_key_is_refused_before_the_first_write() {
    let honest = honest_sibling("s4bfix-arc");
    let (forged_archive, _) = forged_ancestor("s4bfix-arc");
    for adopt in [false, true] {
        let repo = restoring("s4bfix-arc-dest", &honest, false);
        let before = support::store_bytes(&repo);
        let out = archive_import(&repo, &forged_archive, adopt);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "adopt={adopt}: {said}");
        assert!(
            said.contains("forgery"),
            "adopt={adopt}: the refusal names a forgery: {said}"
        );
        // 0.70.0 Series 4b-fix2: the key is a retired one, and the message says so, not *adopted key*. Perturb: `key_kind` answers `adopted` for every key: red.
        assert!(
            said.contains("signature by retired key ") && !said.contains("by adopted key"),
            "adopt={adopt}: the key is named as retired: {said}"
        );
        assert_eq!(
            support::store_bytes(&repo),
            before,
            "adopt={adopt}: nothing is written"
        );
        assert_eq!(
            support::verify(&repo).status.code(),
            Some(0),
            "adopt={adopt}"
        );
    }
}

/// **The bundle form**: `bundle import` refuses the same delivery before the first write, and `bundle preview` reports the same refusal. Perturb: the bundle's forged-signature check walks over
/// the repository alone (`walked_over` given the bundle-less store): red.
#[test]
fn a_bundle_with_a_forged_signature_under_a_retired_key_is_refused_before_the_first_write() {
    let honest = honest_sibling("s4bfix-bnd");
    let (_, forged_bundle) = forged_ancestor("s4bfix-bnd");
    let repo = restoring("s4bfix-bnd-dest", &honest, false);
    let before = support::store_bytes(&repo);

    let preview = support::prikk(&repo)
        .args(["bundle", "preview", "--format", "json", "--input"])
        .arg(&forged_bundle)
        .output()
        .unwrap();
    let preview_said = text(&preview);
    assert!(
        preview_said.contains("forged-publication-signature"),
        "preview reports the refusal import would raise: {preview_said}"
    );

    let out = support::prikk(&repo)
        .args(["bundle", "import", "--input"])
        .arg(&forged_bundle)
        .output()
        .unwrap();
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("forgery"), "{said}");
    assert!(
        said.contains("signature by retired key ") && !said.contains("by adopted key"),
        "the key is named as retired: {said}"
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing is written");
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}

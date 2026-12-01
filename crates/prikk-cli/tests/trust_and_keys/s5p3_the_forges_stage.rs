//! 0.61.0 Series 5 part 3: **planeter's delivery as one test** (`.git-exclude/upstream/planeter/receive/2026-11-30-reply-fresh-stage-and-the-label-notice.md`).
//!
//! 1. A live repository with a chain and a statement-applied key.
//! 2. `trust export`.
//! 3. A fresh `init` stage.
//! 4. `trust import --format json`.
//! 5. `archive import --adopt` of the delivered archive: **`heads/main` is adopted as a local branch** (nothing signed, merged or sealed by the forge).
//! 6. `verify` 0.
//! 7. **A statement made for the live repository's trust tip and a block the stage now holds applies to the stage** (the same trust tip).
//!
//! **And the label case**: a live repository holding a fingerprint-shaped label that is not its key's own (planted with the test-support bypass, as an older prikk made it) imports
//! into the stage, **keeps that binding, marked as the list marks it**, and adds nothing.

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

fn copy_repository(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_repository(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// The forge's commands: no seed anywhere.
fn forge(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env_remove("PRIKK_MAINTAINER_SEED_FILE")
        .env_remove("PRIKK_MAINTAINER_KEY_ID")
        .env_remove("PRIKK_AUTHOR_SEED_FILE")
        .args(args)
        .output()
        .unwrap()
}

fn list(repo: &Path) -> crate::support::json::Value {
    let output = forge(repo, &["trust", "maintainer", "list", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn statement(dir: &Path, tip: &str, block: &str, extra: &[&str], name: &str) -> PathBuf {
    let file = dir.join(format!("{name}.statement"));
    let mut args = vec!["trust", "statement"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&[
        "--trust-tip",
        tip,
        "--in-history",
        block,
        "--out",
        file.to_str().unwrap(),
    ]);
    support::ok(
        &support::prikk(dir)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(&args)
            .output()
            .unwrap(),
        "trust statement",
    );
    file
}

#[test]
fn the_forges_delivery_into_a_fresh_stage() {
    // 1. The live repository: a chain, and a key added by a statement.
    let live = support::unique_repo("s5p3-live");
    support::init(&live);
    support::generation(&live, "heads/main", "a.txt", b"live\n", "genesis");
    support::ok(
        &forge(
            &live,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ops",
                "--public-key",
                &key_hex(0x22),
            ],
        ),
        "add ops",
    );
    let before = list(&live);
    let (tip, block) = (
        before
            .get("for_a_statement")
            .get("trust_tip")
            .as_str()
            .to_string(),
        before
            .get("for_a_statement")
            .get("in_history")
            .as_str()
            .to_string(),
    );
    let desk = support::unique_repo("s5p3-desk");
    let stated = statement(
        &desk,
        &tip,
        &block,
        &[
            "add",
            "--key-id",
            "forge-deploy",
            "--public-key",
            &key_hex(0x71),
        ],
        "add-forge-key",
    );
    support::ok(
        &forge(&live, &["trust", "apply", stated.to_str().unwrap()]),
        "apply",
    );
    // The delivery: a copy of the live repository advanced one generation, exported as an archive (the forge never signs).
    let delivered = support::unique_repo("s5p3-delivered");
    std::fs::remove_dir_all(&delivered).unwrap();
    copy_repository(&live, &delivered);
    support::generation(
        &delivered,
        "heads/main",
        "b.txt",
        b"delivered\n",
        "the delivered work",
    );
    let archive = support::unique_repo("s5p3-archive").join("delivery.archive");
    support::ok(
        &forge(
            &delivered,
            &["archive", "export", archive.to_str().unwrap()],
        ),
        "archive export",
    );
    // 2. trust export.
    let record = support::unique_repo("s5p3-record").join("live.trust");
    support::ok(
        &forge(&live, &["trust", "export", record.to_str().unwrap()]),
        "trust export",
    );
    // 3. A fresh stage.
    let stage = support::unique_repo("s5p3-stage");
    support::init(&stage);
    // 4. trust import --format json.
    let imported = forge(
        &stage,
        &[
            "trust",
            "import",
            record.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    support::ok(&imported, "trust import");
    let doc = parse(&String::from_utf8_lossy(&imported.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "trust-import-v1");
    assert_eq!(
        doc.get("trust_tip").as_str(),
        list(&live).get("trust_tip").as_str()
    );
    // 5. archive import --adopt: heads/main is adopted as the stage's own branch.
    let landed = forge(
        &stage,
        &["archive", "import", archive.to_str().unwrap(), "--adopt"],
    );
    support::ok(&landed, "archive import --adopt");
    assert!(
        text(&landed).contains("heads/main: adopted as a local branch"),
        "{}",
        text(&landed)
    );
    // 6. verify 0, and the stage trusts what the live repository trusts, nothing more.
    let verified = forge(&stage, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
    let keys = |doc: &crate::support::json::Value| format!("{:?}", doc.get("keys"));
    assert_eq!(keys(&list(&stage)), keys(&list(&live)));
    assert_eq!(
        list(&stage).get("trust_tip").as_str(),
        list(&live).get("trust_tip").as_str()
    );
    // 7. A statement made for the live repository's trust tip and a block the stage now holds applies to the stage.
    let now = list(&stage);
    let (stage_tip, stage_block) = (
        now.get("for_a_statement")
            .get("trust_tip")
            .as_str()
            .to_string(),
        now.get("for_a_statement")
            .get("in_history")
            .as_str()
            .to_string(),
    );
    assert_eq!(
        stage_tip,
        list(&live).get("trust_tip").as_str(),
        "the same trust tip"
    );
    let later = statement(
        &desk,
        &stage_tip,
        &stage_block,
        &[
            "add",
            "--key-id",
            "later-key",
            "--public-key",
            &key_hex(0x72),
        ],
        "add-later-key",
    );
    support::ok(
        &forge(&stage, &["trust", "apply", later.to_str().unwrap()]),
        "apply to the stage",
    );
    assert_eq!(
        forge(
            &stage,
            &["trust", "maintainer", "check", "--key-id", "later-key"]
        )
        .status
        .code(),
        Some(0)
    );
}

/// **The label case**: an id of the derived shape that is not its key's own, as an older prikk could adopt it, is imported as it is: the same binding, marked as the list marks it,
/// and nothing added.
#[test]
fn a_fingerprint_shaped_label_that_is_not_the_keys_own_imports_and_stays_marked() {
    let live = support::unique_repo("s5p3-label-live");
    support::init(&live);
    let layout = prikk_store::RepositoryLayout::open(&live).unwrap();
    let public = prikk_crypto::Ed25519KeyPair::from_seed(&[41_u8; 32]).public_key_bytes();
    let label = "ed25519-0000000000000000";
    prikk_store::adopt_unchecked_for_test_support(&layout, label, public).unwrap();
    let source_list = list(&live);
    assert!(
        format!("{:?}", source_list.get("keys")).contains("id-looks-derived-but-is-not-the-keys"),
        "the source marks it: {:?}",
        source_list.get("keys")
    );
    let record = support::unique_repo("s5p3-label-record").join("live.trust");
    support::ok(
        &forge(&live, &["trust", "export", record.to_str().unwrap()]),
        "export",
    );
    let stage = support::unique_repo("s5p3-label-stage");
    support::init(&stage);
    // Re-adding it is refused by this version.
    let readd = forge(
        &stage,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            label,
            "--public-key",
            &support::hex(&public),
        ],
    );
    assert_eq!(readd.status.code(), Some(1), "{}", text(&readd));
    support::ok(
        &forge(&stage, &["trust", "import", record.to_str().unwrap()]),
        "the import keeps it as it is",
    );
    let staged = list(&stage);
    assert_eq!(
        format!("{:?}", staged.get("keys")),
        format!("{:?}", source_list.get("keys"))
    );
    assert!(
        format!("{:?}", staged.get("keys")).contains("id-looks-derived-but-is-not-the-keys"),
        "marked as the list marks it"
    );
    assert_eq!(
        staged.get("trust_tip").as_str(),
        source_list.get("trust_tip").as_str()
    );
    assert_eq!(staged.get("keys").as_array().len(), 1, "nothing added");
    let text_list = text(&forge(&stage, &["trust", "maintainer", "list"]));
    assert!(text_list.contains("note:"), "{text_list}");
}

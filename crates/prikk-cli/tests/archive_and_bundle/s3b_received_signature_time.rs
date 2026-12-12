//! 0.67.0 Series 3 B (F-2e-1): **a received signature's `created_at` is 0, or the delivery is refused before anything is written.** The
//! field is outside what a signature signs (DC-39), and every prikk released so far writes 0 there, so a bundle or archive could carry any
//! value and the store kept it. Each path that admits received signed objects -- `bundle import`, `bundle preview`, `bundle verify`,
//! `archive import`, `archive verify` -- refuses a delivery whose signature carries another value, with one `refusal-v1` id, and the same
//! delivery with 0 there is admitted. (`sync accept`, the patch-exchange path, is held in `prikk-store`'s own accept tests,
//! and its `refusal-v1` id at the CLI in `sync_and_exchange/j3a_sync_accept_json.rs`.)

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, MerkleRoot, ObjectEnvelope, ObjectType, RefKind,
    RefStatePayload, RefUpdatePayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, ObjectWriter, RefPublication, RefStore,
    RepositoryLayout, export_archive, export_bundle, maintainer_signature,
};

const ID: &str = "signature-created-at-not-zero";
pub(super) const KEY_ID: &str = "s3b-maintainer";
pub(super) const SEED: [u8; 32] = [0x5b; 32];

/// A standalone repository publishing `heads/main` at one Root block, every object signed for real; the block's MAINTAINER signature
/// carries `created_at` (unsigned, so the signature still verifies whatever it is).
pub(super) fn source(tag: &str, created_at: u64) -> RepositoryLayout {
    let layout =
        RepositoryLayout::init(support::unique_repo(&format!("s3b-{tag}-src"))).expect("init");
    let signer = Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED).expect("signer");
    let mut store = FileObjectStore::new(layout.clone());

    let block = BlockPayload {
        parent_block_ids: Vec::new(),
        kind: BlockKind::Root,
        patch_ids: Vec::new(),
        state_merkle_root: prikk_store::compute_state_root(&[]).unwrap_or(MerkleRoot([0u8; 32])),
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut block = ObjectEnvelope::unsigned(
        ObjectType::Block,
        2,
        block.to_canonical_bytes().expect("encode block"),
    );
    let block_id = block.object_id();
    let mut signature = maintainer_signature(&signer, ObjectType::Block, block_id).expect("sign");
    signature.created_at = created_at;
    block.add_signature(signature).expect("attach");
    store.write_object(&block).expect("write block");

    let ref_state = RefStatePayload {
        ref_name: "heads/main".to_string(),
        kind: RefKind::Branch,
        target_object_id: block_id,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let mut ref_state = ObjectEnvelope::unsigned(
        ObjectType::RefState,
        1,
        ref_state.to_canonical_bytes().expect("encode ref state"),
    );
    let ref_state_id = ref_state.object_id();
    ref_state
        .add_signature(
            maintainer_signature(&signer, ObjectType::RefState, ref_state_id).expect("sign"),
        )
        .expect("attach");

    let ref_update = RefUpdatePayload {
        ref_name: "heads/main".to_string(),
        old_ref_state_id: None,
        new_ref_state_id: ref_state_id,
        new_target_object_id: block_id,
        update_seq: 1,
        created_at: 0,
        author_key_id: KEY_ID.to_string(),
    };
    let mut ref_update = ObjectEnvelope::unsigned(
        ObjectType::RefUpdate,
        1,
        ref_update.to_canonical_bytes().expect("encode ref update"),
    );
    let ref_update_id = ref_update.object_id();
    ref_update
        .add_signature(
            maintainer_signature(&signer, ObjectType::RefUpdate, ref_update_id).expect("sign"),
        )
        .expect("attach");

    RefStore::new(layout.clone())
        .publish(&RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: None,
            ref_state,
            ref_update,
        })
        .expect("publish heads/main");
    layout
}

/// The bundle and the archive of [`source`], written beside it.
fn deliveries(tag: &str, created_at: u64) -> (PathBuf, PathBuf, PathBuf) {
    let layout = source(tag, created_at);
    let root = layout.root().to_path_buf();
    let bundle = root.with_extension("bundle");
    let (_, bytes) = export_bundle(&layout, "heads/main").expect("export bundle");
    std::fs::write(&bundle, bytes).expect("write bundle");
    let archive = root.with_extension("archive");
    let mut bytes = Vec::new();
    export_archive(&layout, &mut bytes).expect("export archive");
    std::fs::write(&archive, bytes).expect("write archive");
    (root, bundle, archive)
}

fn run(dir: &Path, args: &[&str]) -> Output {
    support::prikk(dir).args(args).output().unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Each admitting command, with the repository it runs in (`None`: a command that needs none).
fn commands(bundle: &Path, archive: &Path) -> Vec<(&'static str, Vec<String>, bool)> {
    let bundle = bundle.to_str().unwrap().to_string();
    let archive = archive.to_str().unwrap().to_string();
    vec![
        (
            "bundle verify",
            vec![
                "bundle".into(),
                "verify".into(),
                "--input".into(),
                bundle.clone(),
            ],
            false,
        ),
        (
            "bundle preview",
            vec![
                "bundle".into(),
                "preview".into(),
                "--input".into(),
                bundle.clone(),
            ],
            true,
        ),
        (
            "bundle import",
            vec!["bundle".into(), "import".into(), "--input".into(), bundle],
            true,
        ),
        (
            "archive verify",
            vec!["archive".into(), "verify".into(), archive.clone()],
            false,
        ),
        (
            "archive import",
            vec!["archive".into(), "import".into(), archive],
            true,
        ),
    ]
}

#[test]
fn every_admitting_path_refuses_a_received_signature_time_before_anything_is_written() {
    let (src, bundle, archive) = deliveries("refused", 7);
    let mut failures = Vec::new();
    for (label, args, in_repository) in commands(&bundle, &archive) {
        for json in [false, true] {
            let repo = support::unique_repo(&format!("s3b-{}-{json}", label.replace(' ', "-")));
            if in_repository {
                support::init(&repo);
            } else {
                std::fs::create_dir_all(&repo).unwrap();
            }
            // Outside a repository (the two `verify` commands), "nothing was written" is an empty directory that stays empty.
            let written = |repo: &Path| {
                if in_repository {
                    support::store_bytes(repo)
                } else {
                    std::fs::read_dir(repo)
                        .unwrap()
                        .map(|entry| (entry.unwrap().path(), Vec::new()))
                        .collect()
                }
            };
            let before = written(&repo);
            let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
            if json {
                args.extend(["--format", "json"]);
            }
            let out = run(&repo, &args);
            let said = text(&out);
            if out.status.code() != Some(1) {
                failures.push(format!(
                    "{label} (json {json}): exit {:?}, not 1\n{said}",
                    out.status.code()
                ));
            }
            if !said.contains("block ") || !said.contains(&format!(
                "carries a signature by {KEY_ID} with created_at 7: that field is not signed, so a received signature must carry 0 there (nothing was written)"
            )) {
                failures.push(format!("{label} (json {json}): the sentence\n{said}"));
            }
            if json {
                let stdout = String::from_utf8_lossy(&out.stdout);
                // A `refusal-v1` document names the id; any other document (a report) is a failure here, read without a panic so every
                // path is reported.
                let document = support::json::parse(&stdout);
                if document.get("schema_version").as_str() != "refusal-v1"
                    || document.get("refusal").as_str() != ID
                {
                    failures.push(format!("{label}: the refusal-v1 id\n{stdout}"));
                }
            }
            if written(&repo) != before {
                failures.push(format!("{label} (json {json}): it wrote something"));
            }
            let _ = std::fs::remove_dir_all(&repo);
        }
    }
    let _ = std::fs::remove_dir_all(&src);
    let _ = std::fs::remove_file(&bundle);
    let _ = std::fs::remove_file(&archive);
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

/// The control: the same delivery, with 0 in the field, is admitted by every one of them.
#[test]
fn the_same_delivery_with_zero_there_is_admitted() {
    let (src, bundle, archive) = deliveries("admitted", 0);
    for (label, args, in_repository) in commands(&bundle, &archive) {
        let repo = support::unique_repo(&format!("s3b-ok-{}", label.replace(' ', "-")));
        if in_repository {
            support::init(&repo);
        } else {
            std::fs::create_dir_all(&repo).unwrap();
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run(&repo, &args);
        assert_eq!(out.status.code(), Some(0), "{label}: {}", text(&out));
        let _ = std::fs::remove_dir_all(&repo);
    }
    let _ = std::fs::remove_dir_all(&src);
    let _ = std::fs::remove_file(&bundle);
    let _ = std::fs::remove_file(&archive);
}

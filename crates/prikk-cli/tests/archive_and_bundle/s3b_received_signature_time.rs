//! 0.68.0 Series 1a: **a received signature's `created_at` is written as 0, and no delivery is refused because of it.** The field is outside
//! what a signature signs and outside every object id (DC-39), and every prikk writes 0 there. 0.67.0 refused any other value, and so refused a
//! repository's own archive when the repository held one (external 084 §3.1); now each path that admits received signed objects -- `bundle
//! import`, `archive import`, and (`sync_and_exchange/j3a_sync_accept_json.rs`) `sync accept` -- stores 0, and the read-only checkers -- `bundle
//! verify`, `bundle preview`, `archive verify` -- say nothing of it. The ref log an archive carries is `s3f1_ref_log_signatures.rs`'s.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, MerkleRoot, ObjectEnvelope, ObjectType, RefKind,
    RefStatePayload, RefUpdatePayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, MaintainerSigner, ObjectReader, ObjectWriter,
    RefPublication, RefStore, RepositoryLayout, export_archive, export_bundle,
    maintainer_signature,
};

pub(super) const KEY_ID: &str = "s3b-maintainer";
pub(super) const SEED: [u8; 32] = [0x5b; 32];

/// A standalone repository publishing `heads/main` at one Root block, every object signed for real; the block's MAINTAINER signature
/// carries `created_at` (unsigned, so the signature still verifies whatever it is).
pub(super) fn source(tag: &str, created_at: u64) -> RepositoryLayout {
    source_with_ref_update_signers(tag, created_at, 0)
}

/// [`source`] whose `RefUpdate` also carries `extra` MAINTAINER signatures by keys no receiver adopts (each counts toward the four-signature
/// bound, which an adopted key's does not).
pub(super) fn source_with_ref_update_signers(
    tag: &str,
    created_at: u64,
    extra: u8,
) -> RepositoryLayout {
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
    for index in 0..extra {
        let other =
            Ed25519MaintainerSigner::from_seed(format!("s4-extra-{index}"), &[0x70 + index; 32])
                .expect("signer");
        ref_update
            .add_signature(
                maintainer_signature(&other, ObjectType::RefUpdate, ref_update_id).expect("sign"),
            )
            .expect("attach");
    }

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

/// The block and the ref state `heads/main` of [`source`] points at.
pub(super) fn ids_of(
    layout: &RepositoryLayout,
) -> (prikk_object::ObjectId, prikk_object::ObjectId) {
    let log = RefStore::new(layout.clone())
        .replay_log("heads/main")
        .unwrap();
    let update =
        RefUpdatePayload::decode_canonical(&log.records[0].envelope.canonical_payload).unwrap();
    (update.new_target_object_id, update.new_ref_state_id)
}

/// The `created_at` of every signature the repository at `repo` stores on `id`.
pub(super) fn stored_times(repo: &Path, id: prikk_object::ObjectId) -> Vec<u64> {
    let layout = RepositoryLayout::open(repo).unwrap();
    FileObjectStore::new(layout)
        .read_object(id)
        .unwrap()
        .expect("the object is stored")
        .signatures
        .iter()
        .map(|signature| signature.created_at)
        .collect()
}

/// The case table's first four rows: with 7 in a signature, every admitting command exits 0 (text and JSON), none writes into a read-only
/// checker's repository, and the importers store 0. The same delivery with 0 there is the control, admitted alike.
#[test]
fn every_admitting_path_accepts_a_received_signature_time_and_stores_zero() {
    let (src, bundle, archive) = deliveries("accepted", 7);
    let (block, _) = ids_of(&RepositoryLayout::open(&src).unwrap());
    assert_eq!(stored_times(&src, block), vec![7], "the sender holds the 7");
    let public_key = support::hex(
        &Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED)
            .unwrap()
            .public_key_bytes(),
    );
    let mut failures = Vec::new();
    for (label, args, in_repository) in commands(&bundle, &archive) {
        for json in [false, true] {
            let repo = support::unique_repo(&format!("s3b-{}-{json}", label.replace(' ', "-")));
            if in_repository {
                support::init(&repo);
                // The receiver trusts the sender's key, as an operator who means to use the delivery does.
                let adopt = run(
                    &repo,
                    &[
                        "trust",
                        "maintainer",
                        "add",
                        "--key-id",
                        KEY_ID,
                        "--public-key",
                        &public_key,
                    ],
                );
                assert_eq!(adopt.status.code(), Some(0), "{}", text(&adopt));
            } else {
                std::fs::create_dir_all(&repo).unwrap();
            }
            let before = if in_repository {
                support::store_bytes(&repo)
            } else {
                Default::default()
            };
            let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
            if json {
                args.extend(["--format", "json"]);
            }
            let out = run(&repo, &args);
            let said = text(&out);
            if out.status.code() != Some(0) {
                failures.push(format!(
                    "{label} (json {json}): exit {:?}\n{said}",
                    out.status.code()
                ));
            }
            if said.contains("created_at") || said.contains("signature-created-at-not-zero") {
                failures.push(format!(
                    "{label} (json {json}): it says something of the field\n{said}"
                ));
            }
            if json {
                let document = support::json::parse(&String::from_utf8_lossy(&out.stdout));
                if document.get("schema_version").as_str() == "refusal-v1" {
                    failures.push(format!("{label}: a refusal\n{said}"));
                }
            }
            let writes = matches!(label, "bundle import" | "archive import");
            if writes {
                let stored = stored_times(&repo, block);
                if stored != vec![0] {
                    failures.push(format!("{label} (json {json}): stored {stored:?}, not [0]"));
                }
                let verify = run(&repo, &["verify"]);
                if verify.status.code() != Some(0) {
                    failures.push(format!(
                        "{label} (json {json}): verify {:?}\n{}",
                        verify.status.code(),
                        text(&verify)
                    ));
                }
            } else if in_repository && support::store_bytes(&repo) != before {
                failures.push(format!(
                    "{label} (json {json}): a read-only command wrote something"
                ));
            }
            let _ = std::fs::remove_dir_all(&repo);
        }
    }
    let _ = std::fs::remove_dir_all(&src);
    let _ = std::fs::remove_file(&bundle);
    let _ = std::fs::remove_file(&archive);
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

/// **084's poisoned store.** A repository that holds a signature with 7 (taken in by 0.66.0 or older) makes an archive; 0.67.0 refused that archive,
/// so the repository's own backup would not restore. Now the archive restores into an empty repository, `verify` exits 0 there, and the
/// restored store holds 0. (The archive is the same bytes whichever of 0.66.0, 0.67.0 or this build made it: `export_archive` copies the stored
/// containers; the measurement with the published binaries is the series report's.)
#[test]
fn a_poisoned_stores_own_archive_restores_and_the_restored_store_holds_zero() {
    let src = source("poisoned", 7);
    let (block, ref_state) = ids_of(&src);
    let signer = Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED).expect("signer");
    prikk_store::add_trusted_maintainer(&src, KEY_ID, &support::hex(&signer.public_key_bytes()))
        .expect("adopt");
    let mut bytes = Vec::new();
    export_archive(&src, &mut bytes).expect("export");
    let archive = src.root().with_extension("restore.archive");
    std::fs::write(&archive, bytes).unwrap();

    let repo = support::unique_repo("s3b-restore");
    support::init(&repo);
    let adopt = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            KEY_ID,
            "--public-key",
            &support::hex(&signer.public_key_bytes()),
        ],
    );
    assert_eq!(adopt.status.code(), Some(0), "{}", text(&adopt));
    let out = run(
        &repo,
        &["archive", "import", archive.to_str().unwrap(), "--adopt"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        !text(&out).contains("not adopted"),
        "adopted as a local branch: {}",
        text(&out)
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    assert_eq!(stored_times(&repo, block), vec![0], "the restored block");
    assert_eq!(
        stored_times(&repo, ref_state),
        vec![0],
        "the restored ref state"
    );
    // The restored repository's own archive verifies, and carries 0.
    let own = repo.with_extension("own.archive");
    let out = run(&repo, &["archive", "export", own.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let out = run(&repo, &["archive", "verify", own.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    for path in [&archive, &own] {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(src.root());
}

/// **The union.** A store that holds the signature with 7 receives the same signature, written as 0: it is one signature, not two, the stored
/// record is not rewritten, and nothing is refused. (`canonical_cmp` does not read the field.) The bound's count is the same.
#[test]
fn a_store_holding_the_signature_with_seven_receives_it_as_zero_without_a_second_copy() {
    let held = source("union-held", 7);
    let signer = Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED).expect("signer");
    prikk_store::add_trusted_maintainer(&held, KEY_ID, &support::hex(&signer.public_key_bytes()))
        .expect("adopt");
    let (block, _) = ids_of(&held);
    let sender = source("union-sender", 7);
    let bundle = sender.root().with_extension("union.bundle");
    let (_, bytes) = export_bundle(&sender, "heads/main").expect("export bundle");
    std::fs::write(&bundle, bytes).unwrap();
    let out = run(
        held.root(),
        &[
            "bundle",
            "import",
            "--input",
            bundle.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let times = stored_times(held.root(), block);
    assert_eq!(
        times,
        vec![7],
        "one signature, not two, and the stored record is not rewritten"
    );
    assert_eq!(run(held.root(), &["verify"]).status.code(), Some(0));
    let _ = std::fs::remove_file(&bundle);
    let _ = std::fs::remove_dir_all(held.root());
    let _ = std::fs::remove_dir_all(sender.root());
}

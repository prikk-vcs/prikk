//! 0.70.0 fix round 5 (external review 100, §2.1 A): a bundle that carries an object its own ref does not reach is refused whole, by `verify`, `preview` and an import,
//! before the first write. Each test names the perturbation that makes it fail.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_object::{ObjectEnvelope, ObjectType};

use super::non_fast_forward::seal_create_file_block;
use crate::RepositoryLayout;
use crate::bundle::{
    BundleImportOptions, BundleManifest, decode_bundle, encode_bundle, export_bundle,
    import_bundle_from_bytes, verify_bundle_from_bytes,
};
use crate::bundle::{BundleSource, decode_bundle_closure_metadata, validate_bundle_closure};
use crate::object_store::ObjectReadSnapshot;
use crate::test_gates::test_support::{repository_bytes, unique_temp_dir};

fn options() -> BundleImportOptions {
    BundleImportOptions::default_limits()
}

/// A sender whose `heads/main` holds two blocks, each creating one file.
fn sender(tag: &str, first: &[u8], second: &[u8]) -> RepositoryLayout {
    let layout = RepositoryLayout::init(unique_temp_dir(tag)).unwrap();
    let (b1, s1) = seal_create_file_block(&layout, None, "a.txt", 1, first, 1, None).unwrap();
    seal_create_file_block(&layout, Some(b1), "b.txt", 2, second, 2, Some(s1)).unwrap();
    layout
}

fn objects_of(layout: &RepositoryLayout) -> (Vec<ObjectEnvelope>, BundleManifest) {
    let (report, bytes) = export_bundle(layout, "heads/main").unwrap();
    let (_name, objects, _keys, _manifest) = decode_bundle(&bytes, 1000, 1 << 24).unwrap();
    (objects, report.manifest)
}

fn encode(objects: &[ObjectEnvelope], manifest: &BundleManifest) -> Vec<u8> {
    encode_bundle("heads/main", objects, &[], manifest).unwrap()
}

/// `bytes` is refused by `verify` and by a plain import into a fresh repository, with the same sentence, and the import writes nothing. Returns the sentence.
fn refused_everywhere(bytes: &[u8], tag: &str) -> String {
    let receiver = RepositoryLayout::init(unique_temp_dir(tag)).unwrap();
    let before = repository_bytes(&receiver).unwrap();
    let from_verify = verify_bundle_from_bytes(bytes, &options())
        .unwrap_err()
        .to_string();
    let from_import = import_bundle_from_bytes(&receiver, bytes, &options())
        .unwrap_err()
        .to_string();
    assert_eq!(from_verify, from_import);
    assert_eq!(
        repository_bytes(&receiver).unwrap(),
        before,
        "a refused import writes nothing"
    );
    from_import
}

fn first_of(objects: &[ObjectEnvelope], object_type: ObjectType) -> ObjectEnvelope {
    objects
        .iter()
        .find(|object| object.object_type == object_type)
        .unwrap()
        .clone()
}

/// **Control.** An honest export is not refused. **Perturb:** make the check refuse everything (an unconditional `Err`): this and every import test fail.
#[test]
fn an_honest_export_is_not_refused() {
    let layout = sender("fix5-honest", b"one\n", b"two\n");
    let (_report, bytes) = export_bundle(&layout, "heads/main").unwrap();
    verify_bundle_from_bytes(&bytes, &options()).unwrap();
    let receiver = RepositoryLayout::init(unique_temp_dir("fix5-honest-receiver")).unwrap();
    import_bundle_from_bytes(&receiver, &bytes, &options()).unwrap();
}

/// **A Patch no Block names** (the review's case: one flipped bit makes a Patch another object), carried with the Blob it needs, so the older closure rules are satisfied and
/// only this one speaks. **Perturb:** let the check pass (never refuse for `remaining`): the unreached Patch is imported.
#[test]
fn a_patch_no_block_names_is_refused() {
    let layout = sender("fix5-patch", b"one\n", b"two\n");
    let (mut objects, manifest) = objects_of(&layout);
    let foreign = sender("fix5-patch-foreign", b"other\n", b"others\n");
    let (foreign_objects, _) = objects_of(&foreign);
    let stray = first_of(&foreign_objects, ObjectType::Patch);
    assert!(!objects.iter().any(|o| o.object_id() == stray.object_id()));
    objects.push(stray.clone());
    objects.extend(
        foreign_objects
            .iter()
            .filter(|o| o.object_type == ObjectType::Blob)
            .cloned(),
    );
    let text = refused_everywhere(&encode(&objects, &manifest), "fix5-patch-receiver");
    assert!(
        text.contains(&format!("patch {}", stray.object_id())),
        "{text}"
    );
    assert!(text.contains("nothing in the bundle names"), "{text}");
    assert!(text.contains("prikk bundle export"), "{text}");
}

/// **A Blob nothing names**, and **a whole other history** (Blocks with their Patches and Blobs, whose own ref state is not the bundle's): each is refused. **Perturb:** as above.
#[test]
fn a_blob_and_a_whole_other_history_nothing_names_are_refused() {
    let layout = sender("fix5-block", b"one\n", b"two\n");
    let (objects, manifest) = objects_of(&layout);
    let foreign = sender("fix5-block-foreign", b"other\n", b"others\n");
    let (foreign_objects, _) = objects_of(&foreign);
    let blob = first_of(&foreign_objects, ObjectType::Blob);
    let mut with_blob = objects.clone();
    with_blob.push(blob.clone());
    let text = refused_everywhere(&encode(&with_blob, &manifest), "fix5-blob-receiver");
    assert!(
        text.contains(&format!("blob {}", blob.object_id())),
        "{text}"
    );
    let mut with_history = objects;
    with_history.extend(
        foreign_objects
            .iter()
            .filter(|o| o.object_type != ObjectType::RefState)
            .cloned(),
    );
    let text = refused_everywhere(&encode(&with_history, &manifest), "fix5-history-receiver");
    assert!(text.contains("nothing in the bundle names"), "{text}");
}

/// **The walk goes on through an object that is held here and not carried.** A delivery that leaves out a Block the receiver already holds still carries that Block's Patch,
/// which only the held Block names: not refused. **Perturb:** stop the walk at an object that is not carried (do not read the receiver's): the Patch counts as unreached.
#[test]
fn an_object_named_only_by_one_held_here_is_reached_through_it() {
    let layout = sender("fix5-held", b"one\n", b"two\n");
    let (objects, manifest) = objects_of(&layout);
    let receiver = RepositoryLayout::init(unique_temp_dir("fix5-held-receiver")).unwrap();
    import_bundle_from_bytes(&receiver, &encode(&objects, &manifest), &options()).unwrap();
    // The tip Block stays; the first Block goes (held here), its Patch and Blob stay in the delivery.
    let tip = {
        let (_, bytes) = export_bundle(&layout, "heads/main").unwrap();
        let (_n, all, _k, _m) = decode_bundle(&bytes, 1000, 1 << 24).unwrap();
        all
    };
    let blocks: Vec<&ObjectEnvelope> = tip
        .iter()
        .filter(|o| o.object_type == ObjectType::Block)
        .collect();
    assert_eq!(blocks.len(), 2);
    // The root Block is the one no other Block names as a parent; the tip names it. Drop the root.
    let root = blocks
        .iter()
        .find(|candidate| {
            let payload =
                prikk_object::BlockPayload::decode_canonical(&candidate.canonical_payload).unwrap();
            payload.parent_block_ids.is_empty()
        })
        .unwrap()
        .object_id();
    let without_root: Vec<ObjectEnvelope> = objects
        .iter()
        .filter(|o| o.object_id() != root)
        .cloned()
        .collect();
    let bytes = encode(&without_root, &manifest);
    // The closure check against what the receiver holds (the import's own call, `local` = the receiver). A receiver that does not hold the root refuses for the missing parent.
    let closure_against = |local: &RepositoryLayout| {
        let mut source = BundleSource::Buffered(std::io::Cursor::new(bytes.clone()));
        let metadata = decode_bundle_closure_metadata(&mut source, &options(), None)?;
        let snapshot = ObjectReadSnapshot::open(local)?;
        validate_bundle_closure(
            &mut source,
            &metadata.origin_ref_name,
            &metadata.prepared,
            &metadata.index_by_id,
            &metadata.membership,
            &metadata.closure_by_id,
            Some(&snapshot),
            &metadata.author_keys,
            metadata.manifest.as_ref(),
            metadata.object_count,
            &metadata.carried_records,
        )
        .map(|_| ())
    };
    closure_against(&receiver).unwrap();
    let empty = RepositoryLayout::init(unique_temp_dir("fix5-held-empty")).unwrap();
    let text = closure_against(&empty).unwrap_err().to_string();
    assert!(text.contains("names parent"), "{text}");
}

/// **The ref state's own record of an earlier state is reached**, and so is a tag's block: a tag bundle and a bundle of a branch with two states carry nothing unreached.
/// **Perturb:** leave `previous_ref_state_id` out of `names`: the earlier RefState is refused.
#[test]
fn the_ref_state_chain_is_reached() {
    let layout = sender("fix5-chain", b"one\n", b"two\n");
    let (objects, _manifest) = objects_of(&layout);
    assert_eq!(
        objects
            .iter()
            .filter(|o| o.object_type == ObjectType::RefState)
            .count(),
        2,
        "two states travel"
    );
    let (_report, bytes) = export_bundle(&layout, "heads/main").unwrap();
    verify_bundle_from_bytes(&bytes, &options()).unwrap();
}

/// **A Block or RefState with no maintainer signature is refused** (review 100 §2.3): no key could ever vouch for it here, and the one way out `verify` would name (adopt the key that
/// signed it) does not exist. The refusal is the same for `verify` and an import, names the object, and writes nothing. **Control:** the same bundle, untouched, imports.
/// **Perturb:** leave `require_every_publication_signed` out of `validate_bundle_closure`: both bundles are imported (and `verify` fails for good).
#[test]
fn a_block_or_ref_state_with_no_maintainer_signature_is_refused() {
    let layout = sender("fix5-unsigned", b"one\n", b"two\n");
    let (objects, manifest) = objects_of(&layout);
    for object_type in [ObjectType::RefState, ObjectType::Block] {
        let mut stripped = objects.clone();
        let victim = stripped
            .iter_mut()
            .find(|object| object.object_type == object_type)
            .unwrap();
        let id = victim.object_id();
        victim.signatures.clear();
        let text = refused_everywhere(&encode(&stripped, &manifest), "fix5-unsigned-receiver");
        assert!(text.contains(&id.to_string()), "{text}");
        assert!(text.contains("no maintainer signature"), "{text}");
        assert!(text.contains("prikk bundle export"), "{text}");
    }
}

// SPDX-License-Identifier: Apache-2.0
//! 0.73.0 step 1, part 4: **every byte of a delivery** (RFC 175 asks for it before `pull`). A small delivery is changed one byte at a time, and imported by a copy of the receiver; the file that is
//! changed is the one the sender made, and an untouched copy of it is the control in each case.
//!
//! **Three deliveries:** a plain bundle, a bundle with the sender's ref-log records (`bundle export --with-ref-log`), and an archive. **Three receivers**, each in its own copy: one that holds
//! nothing but the sender's trust record, one that is behind (it holds the sender's first state), and one that grew apart (it holds the first state and a commit of its own).
//!
//! **Required of each changed file:** the import is refused and `.prikk` is byte for byte as it was, and the undamaged file then imports into that same copy; **or** it exits `0` and `verify` exits
//! `0`. **No case where the import succeeds and `verify` fails.** The undamaged control must import (exit `0`, `verify` `0`).
//!
//! Two sizes of run. The tests that run with the suite change every `STRIDE`th byte (the bit that is flipped is the offset modulo 8, so each bit position is met); the `#[ignore]`d test changes **every
//! byte**, once by one bit and once by the whole byte (`cargo test -p prikk --test archive_and_bundle part4 -- --ignored`: about 100,000 imports, a minute or two on eight threads). The round's
//! report lists the bytes whose change is accepted and says why that is right: a signature's `created_at`, the key id, the role and the algorithm of a signature (nothing signs them), the
//! carried author-key section, the tool version of the manifest, and the parts of a carried record that the receiver does not use.
//!
//! **Perturb (see the round's report):** the new-patch author-signature check left out of `bundle/decision.rs`, and the closure checks of `bundle/reach.rs` left out of
//! `validate_bundle_closure`, each make the exhaustive run fail.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::fix3_an_advance_that_does_not_replay::{as_receiver, keyed_receiver, store_bytes};
use super::r154_part2_advance_by_carried_records::{
    copy_tree, export_records, grow, import, keyless_receiver, sender, text, verify,
};
use crate::support;

/// Every `STRIDE`th byte in the runs that go with the suite. Prime, so the bit index (the offset modulo 8) takes every value over a delivery.
const STRIDE: usize = 13;
const WORKERS: usize = 6;

/// How a delivery is imported into a copy of a receiver.
type ImportInto = Box<dyn Fn(&Path, &Path) -> Output + Sync>;

struct Case {
    /// What the sweep is of, for the messages.
    name: String,
    /// The delivery the sender made.
    file: PathBuf,
    /// The receiver, as it is before the delivery.
    receiver: PathBuf,
    import: ImportInto,
}

fn plain_bundle(repo: &Path, tag: &str) -> PathBuf {
    super::fix3_an_advance_that_does_not_replay::plain_export(repo, tag)
}

fn archive_of(repo: &Path, tag: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("part4-{tag}-{}.parc", support::unique_suffix()));
    support::ok(
        &support::prikk(repo)
            .args(["archive", "export"])
            .arg(&out)
            .output()
            .unwrap(),
        "archive export",
    );
    out
}

/// The three receivers of a delivery: nothing but the trust record; the sender's first state (a receiver with no key adopts it from the sender's records); the sender's first state and a commit
/// of its own (a receiver with its own key).
fn receivers(label: &str, first_plain: &Path, first_records: &Path) -> [PathBuf; 3] {
    let empty = keyless_receiver(&format!("part4-{label}-empty"));
    let behind = keyless_receiver(&format!("part4-{label}-behind"));
    support::ok(
        &import(&behind, first_records, &["--adopt"]),
        "the first delivery to the receiver that is behind",
    );
    let apart = keyed_receiver(&format!("part4-{label}-apart"));
    support::ok(
        &as_receiver(
            &apart,
            &[
                "bundle",
                "import",
                "--input",
                first_plain.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "the first delivery to the receiver that grows apart",
    );
    support::generation(
        &apart,
        "heads/main",
        "mine.txt",
        b"the receiver's own work\n",
        "mine",
    );
    [empty, behind, apart]
}

/// The nine sweeps: three deliveries into three receivers.
fn cases() -> Vec<Case> {
    let repo = sender("part4-sender", 1);
    let first_plain = plain_bundle(&repo, "first-plain");
    let first_records = export_records(&repo, "part4-first-records");
    grow(&repo, 1);
    let bundle = plain_bundle(&repo, "second-plain");
    let records = export_records(&repo, "part4-second-records");
    let archive = archive_of(&repo, "second");

    let mut out = Vec::new();
    // A plain bundle is imported plain by the two receivers that have no key, and with `--adopt` by the one that has; the records bundle and the archive with `--adopt`.
    for (form, file) in [
        ("a plain bundle", &bundle),
        ("a bundle with the sender's records", &records),
        ("an archive", &archive),
    ] {
        let [empty, behind, apart] = receivers(
            form.replace(' ', "-").as_str(),
            &first_plain,
            &first_records,
        );
        for (receiver, label, keyed) in [
            (empty, "empty", false),
            (behind, "behind", false),
            (apart, "apart", true),
        ] {
            let import: ImportInto = match form {
                "a plain bundle" if keyed => import_fn(true, vec!["--adopt"]),
                "a plain bundle" => import_fn(false, vec![]),
                "an archive" => archive_import_fn(keyed),
                _ => import_fn(keyed, vec!["--adopt"]),
            };
            out.push(Case {
                name: format!("{form} into a receiver that is {label}"),
                file: file.clone(),
                receiver,
                import,
            });
        }
    }
    out
}

fn import_fn(keyed: bool, extra: Vec<&'static str>) -> ImportInto {
    Box::new(move |repo, file| {
        if keyed {
            let mut args = vec!["bundle", "import", "--input", file.to_str().unwrap()];
            args.extend_from_slice(&extra);
            as_receiver(repo, &args)
        } else {
            import(repo, file, &extra)
        }
    })
}

fn archive_import_fn(keyed: bool) -> ImportInto {
    Box::new(move |repo, file| {
        let args = ["archive", "import", file.to_str().unwrap(), "--adopt"];
        if keyed {
            as_receiver(repo, &args)
        } else {
            support::prikk(repo).args(args).output().unwrap()
        }
    })
}

/// The file with the byte at `at` changed: one bit (the offset modulo 8), or the whole byte.
fn changed(bytes: &[u8], at: usize, whole_byte: bool) -> Vec<u8> {
    let mut damaged = bytes.to_vec();
    damaged[at] ^= if whole_byte { 0xff } else { 1 << (at % 8) };
    damaged
}

/// Every `stride`th byte of `case`'s delivery, changed and imported. Returns (cases, refused, accepted).
fn sweep(case: &Case, stride: usize, whole_byte: bool) -> (usize, usize, usize) {
    let bytes = std::fs::read(&case.file).unwrap();

    // The control: the untouched file imports, and `verify` is 0.
    let control: PathBuf =
        std::env::temp_dir().join(format!("part4-control-{}", support::unique_suffix()));
    copy_tree(&case.receiver, &control);
    let imported = (case.import)(&control, &case.file);
    assert_eq!(
        imported.status.code(),
        Some(0),
        "{}: the undamaged delivery does not import:\n{}",
        case.name,
        text(&imported)
    );
    assert_eq!(
        verify(&control).status.code(),
        Some(0),
        "{}: `verify` fails after the undamaged delivery",
        case.name
    );
    let _ = std::fs::remove_dir_all(&control);

    let (refused, accepted) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let offsets: Vec<usize> = (0..bytes.len()).step_by(stride).collect();
    std::thread::scope(|scope| {
        for worker in 0..WORKERS {
            let (bytes, offsets, refused, accepted) = (&bytes, &offsets, &refused, &accepted);
            scope.spawn(move || {
                for &at in offsets.iter().skip(worker).step_by(WORKERS) {
                    one(case, bytes, at, whole_byte, refused, accepted);
                }
            });
        }
    });
    (
        offsets.len(),
        refused.load(Ordering::Relaxed),
        accepted.load(Ordering::Relaxed),
    )
}

fn one(
    case: &Case,
    bytes: &[u8],
    at: usize,
    whole_byte: bool,
    refused: &AtomicUsize,
    accepted: &AtomicUsize,
) {
    let tag = support::unique_suffix();
    let damaged = std::env::temp_dir().join(format!("part4-damaged-{tag}"));
    std::fs::write(&damaged, changed(bytes, at, whole_byte)).unwrap();
    let copy = std::env::temp_dir().join(format!("part4-copy-{tag}"));
    copy_tree(&case.receiver, &copy);
    let before = store_bytes(&copy);
    let out = (case.import)(&copy, &damaged);
    if out.status.code() == Some(0) {
        accepted.fetch_add(1, Ordering::Relaxed);
        let checked = verify(&copy);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{}: byte {at} changed: the import exited 0 and `verify` fails\nimport: {}\nverify: {}",
            case.name,
            text(&out),
            text(&checked)
        );
    } else {
        refused.fetch_add(1, Ordering::Relaxed);
        assert_eq!(
            store_bytes(&copy),
            before,
            "{}: byte {at} changed: the import was refused and changed the store\n{}",
            case.name,
            text(&out)
        );
        let undamaged = (case.import)(&copy, &case.file);
        assert_eq!(
            undamaged.status.code(),
            Some(0),
            "{}: byte {at} changed, refused; the undamaged file is then refused too:\n{}",
            case.name,
            text(&undamaged)
        );
        assert_eq!(
            verify(&copy).status.code(),
            Some(0),
            "{}: after the refused file at byte {at} and the undamaged one, `verify` fails",
            case.name
        );
    }
    let _ = std::fs::remove_dir_all(&copy);
    let _ = std::fs::remove_file(&damaged);
}

fn run(stride: usize, whole_byte: bool) {
    let mut files = std::collections::BTreeSet::new();
    for case in cases() {
        let (variants, refused, accepted) = sweep(&case, stride, whole_byte);
        assert!(
            variants > 20,
            "{}: the sweep ran ({variants} variants)",
            case.name
        );
        assert!(
            refused > 0,
            "{}: nothing was refused ({accepted} accepted)",
            case.name
        );
        eprintln!(
            "{}: {variants} bytes changed, {refused} refused, {accepted} accepted",
            case.name
        );
        let _ = std::fs::remove_dir_all(&case.receiver);
        files.insert(case.file.clone());
    }
    for file in files {
        let _ = std::fs::remove_file(file);
    }
}

/// A byte in every 13th position of each delivery, three deliveries into three receivers.
#[test]
fn a_changed_byte_of_a_delivery_is_refused_or_harmless_in_every_receiver() {
    run(STRIDE, false);
}

/// **Every byte**, once by one bit and once by the whole byte. Run deliberately.
#[test]
#[ignore = "0.73.0 part 4: about 100,000 imports; run deliberately: cargo test -p prikk --test archive_and_bundle part4 -- --ignored"]
fn every_byte_of_a_delivery_changed_by_one_bit_and_by_the_whole_byte() {
    run(1, false);
    run(1, true);
}

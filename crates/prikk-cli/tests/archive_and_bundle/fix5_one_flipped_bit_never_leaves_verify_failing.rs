//! 0.70.0 fix round 5 (external review 100, §2.1, §2.3), through the compiled binary: **no single flipped bit in a delivery makes an import succeed and leave `verify` failing.**
//!
//! The review flipped one bit at every byte of a delivery and ran the import, then `verify`: some flips made an object nothing in the delivery reaches (a patch the receiver
//! already holds, now another object), and the import stored it for good. This is a small form of that sweep: one bit in the payload of **each object** (its first, middle and
//! last byte) and in its **signatures** (every eighth byte of what follows the payload), for a delivery the receiver advances on (two forms: the sender's ref-log records with
//! `--adopt`, and a plain bundle imported plain). Each damaged file must be **refused with the store byte for byte as it was**, or **imported with `verify` 0**.
//!
//! **0.70.0 fix 6** adds two receivers and a second requirement. A receiver that **holds nothing** (a first delivery, three forms) and one whose **branch has diverged** (`--adopt`, where nothing advances):
//! one flipped bit in a new patch's author signature, or in the carried key, used to be imported and leave `verify` failing; and after a **refused** damaged file the **undamaged file imports** (it
//! used to be refused as a key rotation where the damaged file had recorded a wrong key).
//!
//! Perturb: leave the `bundle/reach.rs` checks out of `validate_bundle_closure`: the flips that make an unreached patch (or a block with no maintainer signature) come back. Leave the new-patch
//! author-signature check out of `bundle/decision.rs`: the first-delivery and diverged sweeps go red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::fix3_an_advance_that_does_not_replay::{
    as_receiver, keyed_receiver, plain_export, store_bytes,
};
use super::r154_part2_advance_by_carried_records::{
    copy_tree, export_records, grow, import, keyless_receiver, sender, text, verify,
};
use crate::support;
use std::path::{Path, PathBuf};

fn be64(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap())).unwrap()
}

/// The absolute byte offsets worth flipping, one per entry: for each frame, the first, middle and last byte of its payload, and every eighth byte after it (the signatures).
/// The framing is `encode_bundle`'s: magic, the ref name, the object count, one length-prefixed frame per object (type at 8, payload length at 14, payload at 22).
fn offsets(bytes: &[u8]) -> Vec<(usize, String)> {
    let mut at = 8;
    at += 8 + be64(bytes, at);
    let count = be64(bytes, at);
    at += 8;
    let mut out = Vec::new();
    for _ in 0..count {
        let len = be64(bytes, at);
        let frame = at + 8;
        let payload_len = be64(bytes, frame + 14);
        let payload = frame + 22;
        let name = match u16::from_be_bytes([bytes[frame + 8], bytes[frame + 9]]) {
            0x01 => "patch",
            0x02 => "block",
            0x03 => "ref-state",
            0x04 => "ref-update",
            0x07 => "blob",
            _ => "other",
        };
        out.extend(
            [
                payload,
                payload + payload_len / 2,
                payload + payload_len.saturating_sub(1),
            ]
            .map(|at| (at, format!("{name} payload"))),
        );
        out.extend((payload + payload_len..frame + len).step_by(8).map(|at| {
            (
                at,
                format!("{name} signatures, {} bytes in", at - payload - payload_len),
            )
        }));
        at += 8 + len;
    }
    out
}

fn flipped(bytes: &[u8], at: usize, to: &Path) {
    let mut damaged = bytes.to_vec();
    damaged[at] ^= 1;
    std::fs::write(to, damaged).unwrap();
}

/// `bundle import` of `file` into `repo`, as a receiver with its own key (`keyed`) or with none.
fn import_as(repo: &Path, file: &Path, extra: &[&str], keyed: bool) -> std::process::Output {
    if keyed {
        let mut args = vec!["bundle", "import", "--input", file.to_str().unwrap()];
        args.extend_from_slice(extra);
        as_receiver(repo, &args)
    } else {
        import(repo, file, extra)
    }
}

/// `delivery` flipped at each offset, each imported by a copy of `receiver` with `extra`; returns (variants, refused, imported). **After a refused file, the undamaged `delivery` imports into
/// the same copy** (exit 0, `verify` 0).
fn sweep(
    receiver: &Path,
    delivery: &Path,
    extra: &[&str],
    keyed: bool,
    tag: &str,
) -> (usize, usize, usize) {
    let bytes = std::fs::read(delivery).unwrap();
    let damaged =
        std::env::temp_dir().join(format!("fix5-{tag}-{}.pbndl", support::unique_suffix()));
    let (mut variants, mut refused, mut imported) = (0, 0, 0);
    for (at, what) in offsets(&bytes) {
        flipped(&bytes, at, &damaged);
        let copy: PathBuf =
            std::env::temp_dir().join(format!("fix5-{tag}-r-{}", support::unique_suffix()));
        copy_tree(receiver, &copy);
        let before = store_bytes(&copy);
        let out = import_as(&copy, &damaged, extra, keyed);
        variants += 1;
        if out.status.code() == Some(0) {
            imported += 1;
            let checked = verify(&copy);
            assert_eq!(
                checked.status.code(),
                Some(0),
                "one flipped bit at byte {at} of the delivery ({what}): the import exited 0 and `verify` fails\nimport: {}\nverify: {}",
                text(&out),
                text(&checked)
            );
        } else {
            refused += 1;
            assert_eq!(
                store_bytes(&copy),
                before,
                "one flipped bit at byte {at} ({what}): the import was refused and changed the store\n{}",
                text(&out)
            );
            let undamaged = import_as(&copy, delivery, extra, keyed);
            assert_eq!(
                undamaged.status.code(),
                Some(0),
                "one flipped bit at byte {at} ({what}) was refused, and the undamaged file is then refused too:\n{}",
                text(&undamaged)
            );
            let checked = verify(&copy);
            assert_eq!(
                checked.status.code(),
                Some(0),
                "after the refused file at byte {at} ({what}) and the undamaged one, `verify` fails:\n{}",
                text(&checked)
            );
        }
        let _ = std::fs::remove_dir_all(&copy);
    }
    let _ = std::fs::remove_file(&damaged);
    (variants, refused, imported)
}

/// The sender's records, adopted: a receiver with no key of its own holds s1..s2 and is sent s1..s5.
#[test]
fn a_flipped_bit_in_a_records_delivery_is_refused_or_harmless() {
    let repo = sender("fix5-flip-records-sender", 2);
    let first = export_records(&repo, "fix5-flip-first");
    let receiver = keyless_receiver("fix5-flip-records-receiver");
    support::ok(
        &import(&receiver, &first, &["--adopt"]),
        "the first delivery",
    );
    for index in 2..5 {
        grow(&repo, index);
    }
    let second = export_records(&repo, "fix5-flip-second");
    let (variants, refused, imported) = sweep(&receiver, &second, &["--adopt"], false, "records");
    assert!(variants > 100, "the sweep ran ({variants} variants)");
    assert!(
        refused > 0 && imported > 0,
        "refused {refused}, imported {imported}"
    );
    // Control: the undamaged delivery advances and `verify` is 0.
    support::ok(
        &import(&receiver, &second, &["--adopt"]),
        "the undamaged delivery",
    );
    support::ok(&verify(&receiver), "verify after the undamaged delivery");
}

/// A plain bundle, imported plain (the history lands beside the branch): the form every release from 0.60.0 has.
#[test]
fn a_flipped_bit_in_a_plain_delivery_is_refused_or_harmless() {
    let repo = sender("fix5-flip-plain-sender", 2);
    let first = plain_export(&repo, "fix5-flip-plain-first");
    let receiver = keyless_receiver("fix5-flip-plain-receiver");
    support::ok(&import(&receiver, &first, &[]), "the first delivery");
    for index in 2..5 {
        grow(&repo, index);
    }
    let second = plain_export(&repo, "fix5-flip-plain-second");
    let (variants, refused, imported) = sweep(&receiver, &second, &[], false, "plain");
    assert!(variants > 100, "the sweep ran ({variants} variants)");
    assert!(
        refused > 0 && imported > 0,
        "refused {refused}, imported {imported}"
    );
    support::ok(&import(&receiver, &second, &[]), "the undamaged delivery");
    support::ok(&verify(&receiver), "verify after the undamaged delivery");
}

/// **A first delivery** (0.70.0 fix 6): the receiver holds nothing but the sender's trust record; the delivery is the whole history, in three forms.
#[test]
fn a_flipped_bit_in_a_first_delivery_is_refused_or_harmless_and_the_undamaged_file_then_imports() {
    let repo = sender("fix5-flip-first-sender", 3);
    let records = export_records(&repo, "fix5-flip-first-records");
    let plain = plain_export(&repo, "fix5-flip-first-plain");
    for (file, extra, tag) in [
        (&records, vec!["--adopt"], "first-adopt"),
        (&records, vec![], "first-records-plain"),
        (&plain, vec![], "first-plain"),
    ] {
        let receiver = keyless_receiver(&format!("fix5-flip-{tag}-receiver"));
        let (variants, refused, imported) = sweep(&receiver, file, &extra, false, tag);
        assert!(variants > 100, "{tag}: the sweep ran ({variants} variants)");
        assert!(
            refused > 0 && imported > 0,
            "{tag}: refused {refused}, imported {imported}"
        );
        support::ok(&import(&receiver, file, &extra), "the undamaged delivery");
        support::ok(&verify(&receiver), "verify after the undamaged delivery");
    }
}

/// **A branch that has diverged** (0.70.0 fix 6): the receiver adopted s1..s2 with its own key and has made a state of its own; the delivery is s1..s5, `--adopt`, and nothing advances
/// (the branches diverged), so the advance's check never runs: the new patches' signatures are judged all the same.
#[test]
fn a_flipped_bit_in_a_delivery_to_a_diverged_branch_is_refused_or_harmless() {
    let repo = sender("fix5-flip-diverged-sender", 2);
    let first = plain_export(&repo, "fix5-flip-diverged-first");
    let receiver = keyed_receiver("fix5-flip-diverged-receiver");
    support::ok(
        &import_as(&receiver, &first, &["--adopt"], true),
        "the first delivery",
    );
    support::generation(
        &receiver,
        "heads/main",
        "mine.txt",
        b"the receiver's own work\n",
        "mine",
    );
    for index in 2..5 {
        grow(&repo, index);
    }
    let second = plain_export(&repo, "fix5-flip-diverged-second");
    let (variants, refused, imported) = sweep(&receiver, &second, &["--adopt"], true, "diverged");
    assert!(variants > 100, "the sweep ran ({variants} variants)");
    assert!(
        refused > 0 && imported > 0,
        "refused {refused}, imported {imported}"
    );
}

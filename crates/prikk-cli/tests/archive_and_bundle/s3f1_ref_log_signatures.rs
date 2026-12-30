//! 0.67.0 Series 3 fix 1 (S3-1, S3-2): **the ref log an archive carries is checked like the object sections.** An archive holds signed
//! envelopes in two kinds of place: the seven object containers, and the ref log (section kind 7), whose records are `RefUpdate` envelopes.
//! The ref log is decoded by another function than the objects are, so `archive verify` never counted its signatures (`not checked: 0`
//! over a forged one), and `archive import --adopt` stored what it carried, a `created_at` included (0.68.0: written as 0).
//!
//! Each test edits a real export's ref-log section by bytes (one signature, every checksum above it recomputed), so the archive is whole
//! in every way but the one thing named. `editing_nothing_changes_nothing` holds the editor itself: its no-op output is the export, byte
//! for byte, so a refusal below is the edit's and not the editor's.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

use super::s3b_received_signature_time::{KEY_ID, SEED, source};
use prikk_store::{
    Ed25519MaintainerSigner, MaintainerSigner, RefStore, RepositoryLayout, export_archive,
};

fn u64_at(bytes: &[u8], at: usize) -> usize {
    u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap()) as usize
}

/// `archive` with the ref-log section's records edited: `edit(index, envelope bytes, offset of the first byte after the signing key id)`.
/// Every checksum the edit moves is recomputed: the record's, the section's (its trailer and its manifest entry), and the manifest's.
fn edit_ref_log(archive: &[u8], mut edit: impl FnMut(usize, &mut [u8], usize)) -> Vec<u8> {
    let mut b = archive.to_vec();
    let trailer = b.len() - 56;
    assert_eq!(&b[trailer..trailer + 8], b"PRPOEND1");
    let (manifest, manifest_len) = (u64_at(&b, trailer + 8), u64_at(&b, trailer + 16));
    let tool_version_len = u16::from_be_bytes(b[manifest + 12..manifest + 14].try_into().unwrap());
    let count_at = manifest + 14 + tool_version_len as usize;
    let count = u64_at(&b, count_at);
    let mut found = false;
    for index in 0..count {
        let entry = count_at + 8 + 50 * index;
        if u16::from_be_bytes(b[entry..entry + 2].try_into().unwrap()) != 7 {
            continue;
        }
        found = true;
        let section = u64_at(&b, entry + 2);
        let body = section + 18;
        let body_len = u64_at(&b, section + 10);
        let (mut at, mut record) = (body, 0);
        while at < body + body_len {
            assert_eq!(&b[at..at + 8], b"PREFCON1", "a ref-log record");
            let length = u64_at(&b, at + 42);
            let payload = at + 82;
            let signature = {
                let envelope = &b[payload..payload + length];
                let key = KEY_ID.as_bytes();
                let last = envelope
                    .windows(key.len())
                    .rposition(|window| window == key)
                    .expect("the signing key id");
                let after = last + key.len();
                assert_eq!(
                    &envelope[after + 8..after + 12],
                    &[0, 0, 0, 64],
                    "a signature follows"
                );
                after
            };
            edit(record, &mut b[payload..payload + length], signature);
            let checksum =
                prikk_hash::sha256_parts(&[&b[at..at + 50], &b[payload..payload + length]]);
            b[at + 50..at + 82].copy_from_slice(&checksum);
            at = payload + length;
            record += 1;
        }
        let section_checksum = prikk_hash::sha256(&b[section..body + body_len]);
        b[body + body_len..body + body_len + 32].copy_from_slice(&section_checksum);
        b[entry + 18..entry + 50].copy_from_slice(&section_checksum);
    }
    assert!(found, "the archive has a ref-log section");
    let manifest_checksum = prikk_hash::sha256(&b[manifest..manifest + manifest_len]);
    b[trailer + 24..trailer + 56].copy_from_slice(&manifest_checksum);
    b
}

/// An archive of one published branch, signed by [`KEY_ID`], which the archive carries (its source adopted the key).
fn honest(tag: &str) -> (PathBuf, PathBuf, Vec<u8>) {
    let layout = source(tag, 0);
    let signer = Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED).expect("signer");
    prikk_store::add_trusted_maintainer(&layout, KEY_ID, &public_key_hex(&signer)).expect("adopt");
    let mut bytes = Vec::new();
    export_archive(&layout, &mut bytes).expect("export");
    (layout.root().to_path_buf(), PathBuf::new(), bytes)
}

fn public_key_hex(signer: &Ed25519MaintainerSigner) -> String {
    support::hex(&signer.public_key_bytes())
}

fn written(bytes: &[u8], name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "prikk-s3f1-{name}-{}.archive",
        support::unique_suffix()
    ));
    std::fs::write(&path, bytes).unwrap();
    path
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

/// A receiving repository that has adopted [`KEY_ID`], as an operator who trusts the sender has.
fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(&format!("s3f1-{tag}"));
    support::init(&repo);
    let signer = Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED).expect("signer");
    let out = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            KEY_ID,
            "--public-key",
            &public_key_hex(&signer),
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    repo
}

/// `signatures checked: N` from the text report.
fn checked(report: &str) -> usize {
    let line = report
        .lines()
        .find(|line| line.starts_with("signatures checked: "))
        .unwrap_or_else(|| panic!("no count in\n{report}"));
    line["signatures checked: ".len()..]
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn editing_nothing_changes_nothing() {
    let (src, _, bytes) = honest("noop");
    assert_eq!(
        edit_ref_log(&bytes, |_, _, _| {}),
        bytes,
        "the editor is the identity on a no-op"
    );
    let mut records = 0;
    edit_ref_log(&bytes, |_, _, _| records += 1);
    assert_eq!(records, 1, "the fixture's ref log holds one RefUpdate");
    let _ = std::fs::remove_dir_all(src);
}

/// S3-2's count: the ref log's signatures are counted. The fixture signs a block, a ref-state and one `RefUpdate`; `ed8ef471` said 2 (the red control that removes the new check shows it).
#[test]
fn the_ref_logs_signatures_are_counted() {
    let (src, _, bytes) = honest("count");
    let archive = written(&bytes, "count");
    let out = run(&src, &["archive", "verify", archive.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(checked(&text(&out)), 3, "{}", text(&out));
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_file(archive);
}

/// 0.68.0 Series 1a (S3-1 turned round): a `created_at` in a ref-log signature is **written as 0** by `archive import --adopt`, and neither archive
/// command refuses it (0.67.0 refused both, so a store that held one could not restore its own backup). The `RefUpdate` is published as a local
/// branch's step with 0 in the signature, and `verify` exits 0 afterwards.
#[test]
fn a_ref_log_signature_with_a_created_at_is_adopted_and_stored_as_zero() {
    let (src, _, bytes) = honest("time");
    let timed = edit_ref_log(&bytes, |_, envelope, after| {
        envelope[after..after + 8].copy_from_slice(&7_u64.to_be_bytes());
    });
    assert_ne!(timed, bytes);
    let timed = written(&timed, "timed");
    for json in [false, true] {
        let repo = receiver(&format!("time-verify-{json}"));
        let before = support::store_bytes(&repo);
        let mut args = vec!["archive", "verify", timed.to_str().unwrap()];
        if json {
            args.extend(["--format", "json"]);
        }
        let out = run(&repo, &args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "verify (json {json}): {}",
            text(&out)
        );
        assert!(!text(&out).contains("created_at"), "{}", text(&out));
        assert_eq!(support::store_bytes(&repo), before, "verify writes nothing");
        let _ = std::fs::remove_dir_all(&repo);

        let repo = receiver(&format!("time-import-{json}"));
        let mut args = vec!["archive", "import", timed.to_str().unwrap(), "--adopt"];
        if json {
            args.extend(["--format", "json"]);
        }
        let out = run(&repo, &args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "import (json {json}): {}",
            text(&out)
        );
        assert!(!text(&out).contains("not adopted"), "{}", text(&out));
        let log = RefStore::new(RepositoryLayout::open(&repo).unwrap())
            .replay_log("heads/main")
            .unwrap();
        let times: Vec<u64> = log
            .records
            .iter()
            .flat_map(|record| record.envelope.signatures.iter().map(|s| s.created_at))
            .collect();
        assert_eq!(
            times,
            vec![0],
            "the published RefUpdate carries 0 (json {json})"
        );
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
        let _ = std::fs::remove_dir_all(&repo);
    }
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_file(timed);
}

/// S3-2: a ref-log signature by a carried key that does not verify makes the archive inconsistent (`archive verify` exit 1, the record named),
/// and `archive import` refuses before its first write. It used to say `not checked: 0` and import the branch under `remotes/`.
#[test]
fn a_forged_ref_log_signature_fails_archive_verify_and_refuses_the_import() {
    let (src, _, bytes) = honest("forged");
    let forged = edit_ref_log(&bytes, |_, envelope, after| envelope[after + 12 + 5] ^= 1);
    assert_ne!(forged, bytes);
    let forged = written(&forged, "forged");

    let repo = receiver("forged-verify");
    let out = run(
        &repo,
        &[
            "archive",
            "verify",
            forged.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let document = support::json::parse(&String::from_utf8_lossy(&out.stdout));
    let unresolvable = document.get("signatures").get("unresolvable").as_array();
    assert_eq!(unresolvable.len(), 1, "{}", text(&out));
    assert!(
        unresolvable[0].as_str().starts_with("ref-update ")
            && unresolvable[0].as_str().contains("does not verify"),
        "{}",
        text(&out)
    );

    let before = support::store_bytes(&repo);
    let out = run(
        &repo,
        &["archive", "import", forged.to_str().unwrap(), "--adopt"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        text(&out).contains("archive is not internally consistent")
            && text(&out).contains("1 unresolvable signature(s)"),
        "{}",
        text(&out)
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_file(forged);
}

/// 0.73.0 step 1, part 9, row 7: **`archive import` and `archive verify` say the first finding where the archive is not internally consistent**, in a sentence that stands alone: the finding itself (not
/// a count of them), that the report lists every one, and the command that lists them. Fails on the sentence that gave only the counts.
#[test]
fn the_refusal_of_an_inconsistent_archive_names_its_first_finding() {
    let (src, _, bytes) = honest("first-finding");
    let forged = edit_ref_log(&bytes, |_, envelope, after| envelope[after + 12 + 5] ^= 1);
    let forged = written(&forged, "first-finding");
    let repo = receiver("first-finding");
    let verify = run(&repo, &["archive", "verify", forged.to_str().unwrap()]);
    let said_by_verify = text(&verify);
    assert_eq!(verify.status.code(), Some(1), "{said_by_verify}");
    let first = said_by_verify
        .lines()
        .find(|line| line.contains("ref-update ") && line.contains("does not verify"))
        .unwrap_or_else(|| panic!("the report lists the finding: {said_by_verify}"))
        .split_once("ref-update ")
        .map(|(_, rest)| format!("ref-update {rest}"))
        .unwrap();
    assert!(
        said_by_verify.contains("archive is not internally consistent:")
            && said_by_verify.contains(&first)
            && said_by_verify.contains("the report above lists every finding"),
        "verify: {said_by_verify}"
    );
    let import = run(
        &repo,
        &["archive", "import", forged.to_str().unwrap(), "--adopt"],
    );
    let said = text(&import);
    assert_eq!(import.status.code(), Some(1), "{said}");
    assert!(
        said.contains("archive is not internally consistent, so nothing was imported:")
            && said.contains(&first)
            && said.contains("`prikk archive verify <file>` lists every finding"),
        "import: {said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_file(forged);
}

/// S3-2: a ref-log signature by a key the archive does not carry is named *not checked*, and the archive stays consistent: trust is the
/// receiver's.
#[test]
fn a_ref_log_signature_by_a_key_the_archive_does_not_carry_is_named_not_checked() {
    let (src, _, bytes) = honest("uncarried");
    // The last byte of the signing key id, one bit different: another id of the same length, which the archive does not carry.
    let other = edit_ref_log(&bytes, |_, envelope, after| envelope[after - 1] ^= 1);
    assert_ne!(other, bytes);
    let other = written(&other, "uncarried");
    let repo = support::unique_repo("s3f1-uncarried");
    support::init(&repo);
    let out = run(&repo, &["archive", "verify", other.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = text(&out);
    assert!(
        said.lines().any(|line| line.starts_with("ref-update ")
            && line.contains("not checked: MAINTAINER key")
            && line.ends_with("is not carried by this archive")),
        "{said}"
    );
    assert_eq!(
        checked(&said),
        2,
        "the block and the ref-state, which the archive carries the key for: {said}"
    );
    let imported = run(&repo, &["archive", "import", other.to_str().unwrap()]);
    assert_eq!(imported.status.code(), Some(0), "{}", text(&imported));
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_file(other);
}

/// 0.68.0 Series 1a S4 (external 084 §3.4): the signature bound holds on what `archive import --adopt` republishes. A `RefUpdate` in the
/// archive's ref log carrying five counted signatures (by keys the receiver does not adopt; the adopted key's own does not count) is refused whole,
/// before the first write, as an object with five is refused, and the receiver's store is unchanged. Four are taken in.
#[test]
fn a_ref_update_in_the_ref_log_above_the_signature_bound_is_refused_before_anything_is_written() {
    for (extra, refused) in [(4_u8, false), (5, true)] {
        let src = super::s3b_received_signature_time::source_with_ref_update_signers(
            &format!("bound-{extra}"),
            0,
            extra,
        );
        let signer = Ed25519MaintainerSigner::from_seed(KEY_ID.to_string(), &SEED).expect("signer");
        prikk_store::add_trusted_maintainer(&src, KEY_ID, &public_key_hex(&signer)).expect("adopt");
        let mut bytes = Vec::new();
        export_archive(&src, &mut bytes).expect("export");
        let archive = written(&bytes, &format!("bound-{extra}"));
        let repo = receiver(&format!("bound-{extra}"));
        let before = support::store_bytes(&repo);
        let out = run(
            &repo,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
        );
        if refused {
            assert_eq!(out.status.code(), Some(1), "{extra} extra: {}", text(&out));
            assert!(
                text(&out).contains("counted signatures, above the limit of 4"),
                "{}",
                text(&out)
            );
            assert_eq!(support::store_bytes(&repo), before, "nothing was written");
        } else {
            // The adopted key's signature does not count, so four others fill the set exactly: taken in.
            assert_eq!(out.status.code(), Some(0), "{extra} extra: {}", text(&out));
        }
        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(src.root());
        let _ = std::fs::remove_file(archive);
    }
}

/// 0.68.0 Series 1c, case 1: an honest history's archive: every signature it carries is checked and none is named (a Block, a RefState and the
/// ref log's `RefUpdate`: the same three the test above reads two of, with the third altered), and the counts add up to the signatures carried.
#[test]
fn an_honest_archive_checks_every_signature_it_carries() {
    let (src, _, bytes) = honest("sum-honest");
    let archive = written(&bytes, "sum-honest");
    let repo = support::unique_repo("s3f1-sum-honest");
    support::init(&repo);
    let out = run(
        &repo,
        &[
            "archive",
            "verify",
            archive.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let json = support::json::parse(&String::from_utf8_lossy(&out.stdout));
    let signatures = json.get("signatures");
    assert_eq!(
        signatures.get("checked"),
        &support::json::Value::Number("3".to_string()),
        "{json:?}"
    );
    assert_eq!(
        signatures.get("not_checked_count"),
        &support::json::Value::Number("0".to_string()),
        "{json:?}"
    );
    assert!(signatures.get("not_checked").as_array().is_empty());
    assert!(signatures.get("unresolvable").as_array().is_empty());
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(src);
    let _ = std::fs::remove_file(archive);
}

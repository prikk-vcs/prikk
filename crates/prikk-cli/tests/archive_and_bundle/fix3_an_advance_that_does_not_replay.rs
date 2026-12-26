//! 0.70.0 fix round 3, through the compiled binary: **an advance is refused before the first write when a Block it brings does not replay to the root it signs**
//! (RFC 154 §4 condition 3 and §9). The bad Block is made by `PRIKK_TEST_SEAL_WRONG_ROOT` (a `prikk-store` `test-support` hook: a sealed Block signs a root its
//! patches do not produce, as a faulty or hostile adopted maintainer's would).
//!
//! | the delivery | result |
//! |---|---|
//! | an advance whose tip Block does not replay, sender's records or the receiver's own key, current branch or not | exit 1, `delivered-history-fails-verify`, the store byte for byte as it was, no file written, `verify` 0 |
//! | an advance whose **middle** Block does not replay, one after it | the same: held in `prikk-store` (`confirmed_history`'s `an_advance_is_walked…`), since `seal` refuses a parent that does not replay and no command makes this shape |
//! | `bundle preview --adopt` of it | *would refuse* with that id, and no *applies cleanly* beside it |
//! | a **first adoption** of the same bad history | says the line (*did not replay cleanly*), exit 0, as in 0.58.0 |
//! | an advance over a branch whose **own** history already fails | as before (held in `prikk-store`, with the middle shape: no command can make either, `seal` refuses a parent that does not replay) |
//! | a plain import | moves no branch |
//!
//! Each test names the perturbation that turns it red: move the walk back after the publication (`confirm_advance` called from `record_adopted_history`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::r154_part2_advance_by_carried_records::{
    blocks, export_records, import, keyless_receiver, preview, sender, text, verify,
};
use crate::support;
use prikk_store::MaintainerSigner as _;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

const ID: &str = "delivered-history-fails-verify";
const RECEIVER_KEY_ID: &str = "fix3-receiver";
const RECEIVER_SEED: [u8; 32] = [0x53; 32];

/// One generation of the sender whose sealed Block **signs a wrong state root**.
fn bad_generation(repo: &Path, path: &str, content: &[u8]) {
    std::fs::write(repo.join(path), content).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", path),
        "commit the bad generation",
    );
    support::ok(
        &support::prikk(repo)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .env("PRIKK_TEST_SEAL_WRONG_ROOT", "1")
            .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
            .output()
            .unwrap(),
        "seal with a wrong root",
    );
}

pub(super) fn as_receiver(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", RECEIVER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&RECEIVER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

/// A receiver with its own key, adopted, and the sender's key adopted.
pub(super) fn keyed_receiver(tag: &str) -> PathBuf {
    let repo = keyless_receiver(tag);
    let signer =
        prikk_store::Ed25519MaintainerSigner::from_seed(RECEIVER_KEY_ID, &RECEIVER_SEED).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                RECEIVER_KEY_ID,
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "adopt the receiver's own key",
    );
    repo
}

pub(super) fn plain_export(repo: &Path, tag: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("fix3-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(repo)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&out)
            .output()
            .unwrap(),
        "bundle export",
    );
    out
}

/// Every file under `.prikk` (but locks and caches), with its bytes: "the store as it was".
pub(super) fn store_bytes(repo: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_path_buf();
            if path.is_dir() {
                if relative.starts_with(".prikk/cache") {
                    continue;
                }
                walk(&path, root, out);
            } else if path.extension().is_none_or(|ext| ext != "lock") {
                out.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(&repo.join(".prikk"), repo, &mut out);
    out
}

pub(super) fn worktree(repo: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(repo)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name() != ".prikk" && entry.path().is_file())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

/// The refusal, and everything it promises: exit 1 (its id is in the JSON, held by the callers), nothing stored, nothing written, `verify` 0.
pub(super) fn assert_refused(repo: &Path, run: impl Fn() -> Output, what: &str) {
    let (store, files) = (store_bytes(repo), worktree(repo));
    let out = run();
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{what}: {said}");
    assert!(
        said.contains("nothing was written") && said.contains("prikk verify"),
        "{what}: {said}"
    );
    assert_eq!(store_bytes(repo), store, "{what}: the store changed");
    assert_eq!(worktree(repo), files, "{what}: a file was written");
    support::ok(&verify(repo), &format!("{what}: verify"));
}

/// Two sound states, adopted by a receiver; then the sender seals the next state with a wrong root. Returns (sender, receiver, the bad delivery).
fn tip_bad(tag: &str, keyed: bool) -> (PathBuf, PathBuf, PathBuf) {
    let source = sender(&format!("fix3-{tag}-sender"), 2);
    let first = if keyed {
        plain_export(&source, &format!("{tag}-1"))
    } else {
        export_records(&source, &format!("{tag}-1"))
    };
    let receiver = if keyed {
        keyed_receiver(&format!("fix3-{tag}-receiver"))
    } else {
        keyless_receiver(&format!("fix3-{tag}-receiver"))
    };
    support::ok(
        &if keyed {
            as_receiver(
                &receiver,
                &[
                    "bundle",
                    "import",
                    "--input",
                    first.to_str().unwrap(),
                    "--adopt",
                ],
            )
        } else {
            import(&receiver, &first, &["--adopt"])
        },
        "the first adoption",
    );
    bad_generation(&source, "c.txt", b"three\n");
    let bad = if keyed {
        plain_export(&source, &format!("{tag}-2"))
    } else {
        export_records(&source, &format!("{tag}-2"))
    };
    (source, receiver, bad)
}

pub(super) fn adopt(repo: &Path, bundle: &Path, keyed: bool, json: bool) -> Output {
    let mut args = vec![
        "bundle",
        "import",
        "--input",
        bundle.to_str().unwrap(),
        "--adopt",
    ];
    if json {
        args.extend_from_slice(&["--format", "json"]);
    }
    if keyed {
        as_receiver(repo, &args)
    } else {
        support::prikk(repo).args(args).output().unwrap()
    }
}

#[test]
fn an_advance_whose_tip_block_does_not_replay_is_refused_before_the_first_write_by_either_way_of_publishing()
 {
    // Perturbation: walk after the publication (the 0.70.0 shipped order): the import exits 0, publishes, writes the file, and `verify` is 1.
    for keyed in [false, true] {
        let (_source, receiver, bad) = tip_bad(if keyed { "tip-k" } else { "tip-r" }, keyed);
        assert_eq!(blocks(&receiver), 2);
        assert_refused(
            &receiver,
            || adopt(&receiver, &bad, keyed, false),
            if keyed {
                "own key, tip"
            } else {
                "records, tip"
            },
        );
        let refused = adopt(&receiver, &bad, keyed, true);
        assert!(
            text(&refused).contains(&format!("\"refusal\": \"{ID}\"")),
            "{}",
            text(&refused)
        );
        assert_eq!(blocks(&receiver), 2, "the branch did not move");
    }
}

#[test]
fn the_preview_says_would_refuse_with_the_id_and_does_not_say_it_applies_cleanly() {
    // Perturbation: leave the preview's conflict answer as the patches give it: *conflict: none, applies cleanly* beside the refusal.
    let (_source, receiver, bad) = tip_bad("preview", false);
    let before = store_bytes(&receiver);
    let said = text(&preview(&receiver, &bad, false));
    assert!(
        said.contains(&format!(
            "bundle import of this delivery would refuse: {ID}"
        )),
        "{said}"
    );
    assert!(!said.contains("applies cleanly"), "{said}");
    assert!(!said.contains("advanced by 1 state"), "{said}");
    let json = text(&preview(&receiver, &bad, true));
    assert!(json.contains(ID), "{json}");
    assert!(!json.contains("applies-cleanly"), "{json}");
    assert_eq!(store_bytes(&receiver), before, "a preview writes nothing");
}

#[test]
fn a_first_adoption_of_a_history_that_does_not_replay_is_refused_and_the_plain_import_still_brings_it()
 {
    // 0.71.0 Series 3c: 0.70.0 adopted it with a line (a backup that would not come back was the reason). An import that succeeds and leaves `verify` failing is what 3c removes: the first adoption is
    // refused before the first write, and the way that still reads files is the same import without `--adopt` (`series3c_*` walks it to the end).
    // Perturbation: leave the first adoption unjudged (`advance_check::verify_advance` with no base).
    let (source, _receiver, _bad) = tip_bad("first", false);
    let all = export_records(&source, "first-all");
    let fresh = keyless_receiver("fix3-first-fresh");
    assert_refused(
        &fresh,
        || adopt(&fresh, &all, false, false),
        "a first adoption",
    );
    let said = text(&adopt(&fresh, &all, false, false));
    assert!(said.contains("without `--adopt`"), "{said}");
    let plain = import(&fresh, &all, &[]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain));
    support::ok(&verify(&fresh), "verify after the plain import");
}

#[test]
fn a_plain_import_of_the_bad_delivery_moves_no_branch() {
    let (_source, receiver, bad) = tip_bad("plain", false);
    let before = blocks(&receiver);
    let out = import(&receiver, &bad, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(blocks(&receiver), before);
}

#[test]
fn the_same_refusal_where_another_branch_is_current() {
    // Perturbation: refuse only for the current branch (the files are what the old order wrote there; the pointer and the log are written for either).
    let (_source, receiver, bad) = tip_bad("other", true);
    support::ok(
        &as_receiver(
            &receiver,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "branch create",
    );
    support::ok(
        &as_receiver(&receiver, &["branch", "switch", "heads/other"]),
        "branch switch",
    );
    assert_refused(
        &receiver,
        || adopt(&receiver, &bad, true, false),
        "another branch is current",
    );
}
